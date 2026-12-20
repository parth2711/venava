use crate::{App, draw::*, library::Track};

pub const BG: u32 = 0x151417;
const RAIL: u32 = 0x100f12;
const BAR: u32 = 0x201e22;
pub const TEXT: u32 = 0xfff8ee;
pub const DIM: u32 = 0xb5aeb5;
pub const ACC: u32 = 0xffb692;
const ACTIVE: u32 = 0x382a29;
pub const FIELD: u32 = 0x28262b;
pub const FOOT: i32 = 96;
pub const HEAD: i32 = 78;
pub const MIXES: [&str; 6] = ["Ambient", "Hip-hop", "Lo-fi", "Dance", "Jazz", "Indie"];
pub const NAV: [&str; 6] = [
    "Discover",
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
    Artist(usize),
    Refresh,
    PlayAll,
}
use Action::*;
pub const ARTISTS: [&str; 3] = ["Billie Holiday", "Louis Armstrong", "Duke Ellington"];
pub fn art(t: &Track) -> usize {
    let s = format!("{} {} {}", t.artist, t.title, t.album).to_lowercase();
    for (i, a) in ARTISTS.iter().enumerate() {
        if s.contains(&a.to_lowercase()) {
            return 16 + i;
        }
    }
    // Pick consistently within a matching photographic theme. Named artists
    // above take precedence over genre and title matches.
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
        (
            "dance|edm|techno|rave|dubstep|trance|festival|house|electronic",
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
    if w < 980 { 174 } else { 204 }
}
pub fn search_box(w: i32) -> Box2 {
    let x = rail(w) + 32;
    [x, 19, (w - x - 215).min(478), 41]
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
            self.c.round(b, 10, 0x39353b)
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
        let b = [x, y, w, 38];
        let hot = self.hit(b, a);
        self.c.round(b, 19, if hot { TEXT } else { self.accent });
        self.c.icon([x + 13, y, 23, 38], icon, 15, BG);
        self.c.label([x + 42, y, w - 46, 37], text, 14, 650, BG)
    }
    fn page(&mut self) {
        let (a, c) = (self.app, self.c);
        let (w, h) = (a.w, a.h);
        let side = rail(w);
        c.fill([0, 0, w, h], BG);
        c.fill([0, 0, side, h], RAIL);
        self.hit([16, 12, side - 32, 48], Secret);
        c.icon([20, 16, 40, 42], 0xe8d6, 32, self.accent);
        c.label([65, 9, 96, 52], "flay", 32, 750, TEXT);
        for (i, code) in [0xe80f, 0xe8b7, 0xeb51, 0xe823, 0xea37].iter().enumerate() {
            let y = if i == 0 { 83 } else { 119 + 46 * i as i32 };
            let b = [13, y, side - 26, 41];
            let selected = i == a.page;
            let hot = self.hit(b, Nav(i));
            if hot || selected {
                c.round(b, 10, if selected { ACTIVE } else { BAR })
            }
            let col = if selected {
                self.accent
            } else if hot {
                TEXT
            } else {
                DIM
            };
            c.icon([22, y, 32, 41], *code, 18, col);
            c.label([62, y, side - 77, 40], NAV[i], 15, 550, col);
        }
        c.label([27, 134, 135, 24], "Y O U R   M U S I C", 11, 650, 0x968e99);
        c.fill([25, 365, side - 50, 1], 0x302e33);
        let hot = self.hit([13, 380, side - 26, 44], Folder);
        c.icon(
            [21, 380, 32, 44],
            0xe710,
            16,
            if hot { TEXT } else { self.accent },
        );
        c.label(
            [62, 380, side - 72, 44],
            if a.scanning {
                "Scanning…"
            } else {
                "Add folder"
            },
            14,
            550,
            if hot { TEXT } else { DIM },
        );
        c.label(
            [27, h - FOOT - 45, side - 34, 24],
            &format!("{} local tracks", a.lib.songs.len()),
            12,
            400,
            DIM,
        );
        let x = side + 32;
        let width = w - x - 32;
        let mut y = HEAD - a.scroll;
        c.clip([side, HEAD, w - side, h - HEAD - FOOT]);
        if a.page == 0 {
            let hero = (width / 4).clamp(182, 265);
            if y + hero >= HEAD {
                c.photo([x, y, width, hero], 18, 0);
                let t = y + hero / 2 - 77;
                c.label(
                    [x + 30, t, 300, 20],
                    "F L A Y    S E L E C T S",
                    12,
                    700,
                    self.accent,
                );
                c.label(
                    [x + 28, t + 16, width - 56, 63],
                    if a.alternate {
                        "Blue Hour"
                    } else {
                        "Night Drive"
                    },
                    46,
                    750,
                    TEXT,
                );
                c.label(
                    [x + 31, t + 81, width - 60, 23],
                    if a.alternate {
                        "Slow jazz for the last light of day."
                    } else {
                        "Neon synths and late-night electronica."
                    },
                    15,
                    500,
                    TEXT,
                );
                self.pill(x + 30, t + 117, 120, Hero, "Play mix", 0xe768)
            }
            y += hero + 19;
            let size = (width - 5 * 16) / 6;
            if y + size + 84 >= HEAD {
                c.label([x, y, width, 33], "Find your mood", 22, 650, TEXT);
                for (i, name) in MIXES.iter().enumerate() {
                    let left = x + (width + 16) * i as i32 / 6;
                    let hot = self.hit([left, y + 46, size, size + 30], Mix(i));
                    c.photo([left, y + 46, size, size], 12, i + 1);
                    c.label(
                        [left + 2, y + size + 49, size - 2, 28],
                        name,
                        15,
                        600,
                        if hot { self.accent } else { TEXT },
                    );
                    if hot {
                        let b = [left + size - 41, y + size + 5, 32, 32];
                        c.round(b, 16, self.accent);
                        c.icon(b, 0xe768, 14, BG)
                    }
                }
            }
            y += size + 94;
            c.label([x, y, width - 42, 34], "Trending on Audius", 22, 650, TEXT);
            self.button([x + width - 36, y, 36, 34], Refresh, 0xe72c, 16, false);
            y += 46;
        } else {
            if a.page == 5 && a.title == "Midnight companion" {
                c.photo([x, y, 68, 68], 17, 28);
            }
            let title = if a.page == 5 {
                a.title.as_str()
            } else {
                NAV[a.page]
            };
            let inset = if a.page == 5 && a.title == "Midnight companion" {
                82
            } else {
                0
            };
            c.label(
                [x + inset, y, width - 144 - inset, 50],
                title,
                32,
                700,
                TEXT,
            );
            if !a.rows.is_empty() {
                self.pill(x + width - 115, y + 7, 115, PlayAll, "Play all", 0xe768)
            }
            c.label(
                [x + inset, y + 52, width - inset, 24],
                &format!(
                    "{} tracks  ·  {}",
                    a.rows.len(),
                    if a.page == 5 { "Audius" } else { "Flay" }
                ),
                14,
                450,
                DIM,
            );
            y += 88;
        }
        if a.rows.is_empty() {
            let message = if a.loading && (a.page == 0 || a.page == 5) {
                "Loading music…"
            } else if !a.error.is_empty() {
                &a.error
            } else {
                match a.page {
                    0 | 5 => "No tracks found. Try another search.",
                    1 if a.filter.is_empty() => "Add a music folder to start listening offline.",
                    2 => "Use the heart beside a song to save it here.",
                    3 => "Songs you play will appear here.",
                    4 => "Play a song to start your queue.",
                    _ => "No matching tracks.",
                }
            };
            c.label([x, y + 10, width, 34], message, 16, 450, DIM);
            if a.page == 1 {
                self.pill(x, y + 60, 144, Folder, "Add folder", 0xe8b7)
            }
            if matches!(a.page, 0 | 5) && !a.loading {
                self.pill(x, y + 60, 118, Refresh, "Retry", 0xe72c)
            }
            y += 120;
        }
        let first = ((HEAD - y) / 62).max(0) as usize;
        for (i, t) in a.rows.iter().enumerate().skip(first) {
            let top = y + 62 * i as i32;
            if top >= h - FOOT {
                break;
            }
            let current = a.player.current().is_some_and(|p| p.source == t.source);
            let hot = self.hit([x, top, width, 60], Row(i));
            if current || hot {
                c.round([x, top, width, 60], 10, if current { ACTIVE } else { BAR })
            }
            c.photo([x + 9, top + 8, 44, 44], 7, art(t));
            let tw = (width * 55 / 100).min(width - 174);
            c.label(
                [x + 66, top + 6, tw - 70, 24],
                &t.title,
                15,
                600,
                if current { self.accent } else { TEXT },
            );
            c.label([x + 66, top + 29, tw - 70, 22], &t.artist, 13, 400, DIM);
            c.label(
                [x + tw + 15, top, width - tw - 137, 60],
                &t.album,
                13,
                400,
                DIM,
            );
            let liked = a.liked(t);
            self.button(
                [x + width - 111, top + 11, 38, 38],
                Like(i),
                if liked { 0xeb52 } else { 0xeb51 },
                16,
                liked,
            );
            c.label([x + width - 62, top, 58, 60], &time(t.secs), 13, 450, DIM);
        }
        y += 62 * a.rows.len() as i32;
        if a.page == 0 {
            c.label(
                [x, y + 19, width, 36],
                "From the jazz archives",
                22,
                650,
                TEXT,
            );
            for (i, name) in ARTISTS.iter().enumerate() {
                let l = x + i as i32 * (width + 12) / 3;
                let b = [l, y + 67, (width - 24) / 3, 72];
                let hot = self.hit(b, Artist(i));
                c.round(b, 12, if hot { ACTIVE } else { BAR });
                c.photo([l + 10, y + 77, 52, 52], 8, 16 + i);
                c.label([l + 71, y + 67, b[2] - 75, 72], name, 14, 600, TEXT);
            }
            y += 158;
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
                0x534d56,
            );
        }
        c.fill([side, 0, w - side, HEAD], BG);
        let b = search_box(w);
        let hot = self.hit(b, Search);
        c.round(b, 20, if hot { 0x302e33 } else { FIELD });
        c.icon([x + 8, 19, 35, 41], 0xe721, 16, DIM);
        if a.query.is_empty() && !a.editing {
            c.label(
                [x + 46, 19, b[2] - 80, 40],
                if matches!(a.page, 0 | 5) {
                    "Search Audius for songs or artists"
                } else {
                    "Filter this list"
                },
                14,
                400,
                DIM,
            );
        } else {
            self.button([x + b[2] - 36, 24, 30, 30], Clear, 0xe711, 13, false)
        }
        for (action, code, label, left) in [
            (Tray, 0xe74b, "Tray", w - 198),
            (Dock, 0xe73f, "Dock", w - 112),
        ] {
            let b = [left, 21, 80, 36];
            let hot = self.hit(b, action);
            c.round(b, 17, if hot { ACTIVE } else { FIELD });
            c.icon(
                [left + 6, 21, 28, 36],
                code,
                15,
                if hot { self.accent } else { DIM },
            );
            c.label([left + 35, 21, 44, 35], label, 14, 550, TEXT)
        }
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
        let hot = self.hit(b, action);
        let n = (w as f64 * value.clamp(0., 1.)) as i32;
        self.c.round([x, y + h / 2 - 2, w, 4], 2, 0x504b52);
        if n > 0 {
            self.c.round([x, y + h / 2 - 2, n, 4], 2, self.accent)
        }
        if hot || action == Volume {
            self.c.round([x + n - 5, y + h / 2 - 5, 10, 10], 5, TEXT)
        }
    }
    fn footer(&mut self) {
        let (a, c) = (self.app, self.c);
        let (w, h) = (a.w, a.h);
        let p = &a.player;
        let dock = a.dock;
        let y = if dock { 0 } else { h - FOOT };
        let cy = if dock { (h - 10) / 2 } else { y + 48 };
        c.fill([0, y, w, h - y], BAR);
        c.fill([0, y, w, 1], 0x353137);
        let left = if dock { 12 } else { 24 };
        let sz = if dock { 48 } else { 56 };
        let title_end = if dock { w - 205 } else { w * 26 / 100 - 20 };
        let title_x = left + sz + 13;
        let mut title = "Ready to play";
        let mut artist = "Pick a song or mix";
        if let Some(t) = p.current() {
            c.photo([left, cy - sz / 2, sz, sz], 9, art(t));
            title = &t.title;
            artist = if p.failed {
                "Playback unavailable"
            } else if p.buffering && p.playing {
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
            [title_x, cy - 24, title_end - title_x, 25],
            title,
            15,
            600,
            TEXT,
        );
        c.label([title_x, cy, title_end - title_x, 22], artist, 13, 400, DIM);
        let mid = if dock { w - 100 } else { w / 2 };
        let py = if dock { cy } else { y + 32 };
        if !dock {
            self.button([mid - 118, py - 17, 34, 34], Shuffle, 0xe8b1, 17, p.shuffle);
            self.button([mid + 84, py - 17, 34, 34], Repeat, 0xe8ed, 17, p.repeat);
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
        let gap = if dock { 42 } else { 52 };
        self.button([mid - gap - 16, py - 17, 32, 34], Prev, 0xe892, 18, false);
        self.button([mid + gap - 16, py - 17, 32, 34], Next, 0xe893, 18, false);
        let b = [mid - 20, py - 20, 40, 40];
        let hot = self.hit(b, Toggle);
        c.round(b, 20, if hot { TEXT } else { self.accent });
        c.icon(b, if p.playing { 0xe769 } else { 0xe768 }, 18, BG);
        let (pos, len) = p.timeline();
        let b = seek_box(w, h, dock);
        self.slider(b, pos / len.max(1.), Seek);
        if !dock {
            c.label(
                [b[0] - 46, b[1] - 2, 44, 24],
                &time(pos as u64),
                12,
                450,
                DIM,
            );
            c.label(
                [b[0] + b[2] + 12, b[1] - 2, 50, 24],
                &time(len as u64),
                12,
                450,
                DIM,
            );
        }
    }
}
