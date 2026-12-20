use crate::library::Song;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer},
    },
    core::{HSTRING, Result},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const ENDED: u32 = WM_APP + 1;
pub const FAILED: u32 = WM_APP + 2;
pub const CHANGED: u32 = WM_APP + 3;
pub const TRANSPORT: u32 = WM_APP + 4;
pub struct Player {
    engine: MediaPlayer,
    pub queue: Vec<Song>,
    pub index: usize,
    pub playing: bool,
    pub buffering: bool,
    prepared: bool,
    pub repeat: bool,
    pub shuffle: bool,
    pub failed: bool,
    pub volume: f64,
    pub muted: bool,
}

impl Player {
    pub fn new(hwnd: usize, volume: f64) -> Result<Self> {
        let engine = MediaPlayer::new()?;
        engine.SetAutoPlay(false)?;
        engine.SetVolume(volume)?;
        // The desktop app owns the queue, so explicitly route the system buttons.
        if let Ok(controls) = engine.SystemMediaTransportControls() {
            use windows::Media::{
                SystemMediaTransportControls as Controls,
                SystemMediaTransportControlsButtonPressedEventArgs as Args,
            };
            let connected = controls.ButtonPressed(&TypedEventHandler::<Controls, Args>::new(
                move |_, args| {
                    if let Some(args) = args.as_ref() {
                        unsafe {
                            PostMessageW(hwnd as _, TRANSPORT, args.Button()?.0 as usize, 0);
                        }
                    }
                    Ok(())
                },
            ));
            if connected.is_ok() {
                if let Ok(manager) = engine.CommandManager() {
                    let _ = manager.SetIsEnabled(false);
                }
                let _ = controls.SetIsPlayEnabled(true);
                let _ = controls.SetIsPauseEnabled(true);
                let _ = controls.SetIsNextEnabled(true);
                let _ = controls.SetIsPreviousEnabled(true);
            }
        }
        engine.MediaEnded(&TypedEventHandler::new(move |_, _| {
            unsafe {
                PostMessageW(hwnd as _, ENDED, 0, 0);
            }
            Ok(())
        }))?;
        engine.MediaFailed(&TypedEventHandler::new(move |_, _| {
            unsafe {
                PostMessageW(hwnd as _, FAILED, 0, 0);
            }
            Ok(())
        }))?;
        engine
            .PlaybackSession()?
            .PlaybackStateChanged(&TypedEventHandler::new(move |_, _| {
                unsafe {
                    PostMessageW(hwnd as _, CHANGED, 0, 0);
                }
                Ok(())
            }))?;
        Ok(Self {
            engine,
            queue: vec![],
            index: 0,
            playing: false,
            buffering: false,
            prepared: false,
            repeat: false,
            shuffle: false,
            volume,
            muted: false,
            failed: false,
        })
    }
    pub fn refresh(&mut self) {
        if let Ok(state) = self
            .engine
            .PlaybackSession()
            .and_then(|s| s.PlaybackState())
        {
            self.buffering = matches!(
                state,
                MediaPlaybackState::Opening | MediaPlaybackState::Buffering
            );
            if state == MediaPlaybackState::Playing {
                self.playing = true;
                self.failed = false;
            } else if state == MediaPlaybackState::Paused {
                self.playing = false;
            }
        }
    }
    pub fn current(&self) -> Option<&Song> {
        self.queue.get(self.index)
    }
    pub fn publish(&self) -> Result<()> {
        use windows::Media::{MediaPlaybackStatus as Status, MediaPlaybackType};
        let Some(t) = self.current() else {
            return Ok(());
        };
        let smtc = self.engine.SystemMediaTransportControls()?;
        smtc.SetIsEnabled(true)?;
        smtc.SetPlaybackStatus(if self.failed {
            Status::Stopped
        } else if self.playing {
            Status::Playing
        } else {
            Status::Paused
        })?;
        let view = smtc.DisplayUpdater()?;
        view.SetType(MediaPlaybackType::Music)?;
        let props = view.MusicProperties()?;
        props.SetTitle(&HSTRING::from(&t.title))?;
        props.SetArtist(&HSTRING::from(&t.artist))?;
        // Feed the same bundled photograph to Windows, even when offline.
        if let Ok(thumb) = thumbnail(crate::ui::art(t)) {
            let _ = view.SetThumbnail(&thumb);
        }
        view.Update()
    }
    pub fn start(&mut self, index: usize) -> Result<()> {
        let Some(t) = self.queue.get(index) else {
            return Ok(());
        };
        self.index = index;
        self.failed = false;
        self.prepared = false;
        let uri = t.uri();
        self.play_uri(uri)
    }
    pub fn start_resolved(&mut self, index: usize, resolved_url: String) -> Result<()> {
        if index >= self.queue.len() {
            return Ok(());
        }
        self.index = index;
        self.failed = false;
        self.prepared = true;
        self.play_uri(resolved_url)
    }
    pub fn pause_local(&mut self) {
        let _ = self.engine.Pause();
        self.playing = false;
        self.buffering = false;
    }
    pub fn retry(&mut self) -> bool {
        if !self.prepared || !self.buffering || !self.playing {
            return false;
        }
        self.prepared = false;
        self.play_uri(self.queue[self.index].uri()).is_ok()
    }
    fn play_uri(&mut self, url: String) -> Result<()> {
        let uri = Uri::CreateUri(&HSTRING::from(url))?;
        let media = MediaSource::CreateFromUri(&uri)?;
        self.engine.SetSource(&media)?;
        self.engine.Play()?;
        self.buffering = true;
        self.playing = true;
        Ok(())
    }
    pub fn next(&self, back: bool, automatic: bool) -> Option<usize> {
        let n = self.queue.len();
        if n == 0 {
            return None;
        }
        if automatic && self.repeat {
            return Some(self.index);
        }
        if back {
            return Some((self.index + n - 1) % n);
        }
        if self.shuffle && n > 1 {
            let seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos() as usize;
            return Some((self.index + 1 + seed % (n - 1)) % n);
        }
        if automatic && self.index + 1 == n {
            return None;
        }
        Some((self.index + 1) % n)
    }
    pub fn toggle(&mut self) -> Result<()> {
        if self.failed {
            return self.start(self.index);
        }
        if self.playing {
            self.engine.Pause()?
        } else {
            self.engine.Play()?
        }
        self.playing = !self.playing;
        Ok(())
    }
    pub fn timeline(&self) -> (f64, f64) {
        let fallback = self.current().map_or(0., |t| t.secs as f64);
        if let Ok(s) = self.engine.PlaybackSession() {
            let pos = s.Position().map_or(0., |v| v.Duration as f64 / 1e7);
            let len = s.NaturalDuration().map_or(0., |v| v.Duration as f64 / 1e7);
            (pos, if len > 0. { len } else { fallback })
        } else {
            (0., fallback)
        }
    }
    pub fn seek(&self, seconds: f64) {
        if let Ok(s) = self.engine.PlaybackSession() {
            let _ = s.SetPosition(TimeSpan {
                Duration: (seconds.max(0.) * 1e7) as i64,
            });
        }
    }
    pub fn volume(&mut self, v: f64) {
        self.volume = v.clamp(0., 1.);
        self.muted = false;
        let _ = self.engine.SetIsMuted(false);
        let _ = self.engine.SetVolume(self.volume);
    }
    pub fn mute(&mut self) {
        self.muted = !self.muted;
        let _ = self.engine.SetIsMuted(self.muted);
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.engine.Close();
    }
}
fn thumbnail(index: usize) -> Result<windows::Storage::Streams::RandomAccessStreamReference> {
    use windows::{
        Storage::Streams::{IRandomAccessStream, RandomAccessStreamReference},
        Win32::{
            System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream},
            UI::Shell::SHCreateMemStream,
        },
    };
    let stream = unsafe { SHCreateMemStream(Some(crate::draw::PHOTOS[index])) }
        .ok_or_else(windows::core::Error::from_thread)?;
    let data: IRandomAccessStream =
        unsafe { CreateRandomAccessStreamOverStream(&stream, BSOS_DEFAULT)? };
    RandomAccessStreamReference::CreateFromStream(&data)
}
