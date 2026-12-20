//! Launch Spotify separately. Only the selected desktop session receives a
//! Windows transport request. No account data or Spotify content is imported.
use crate::{draw::wide, library::encode};
use std::ptr::null_mut;
use windows::{
    Media::Control::GlobalSystemMediaTransportControlsSessionManager as Sessions,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result,
};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

fn links(query: &str) -> (String, String) {
    let q = encode(query.trim(), false);
    if q.is_empty() {
        return ("spotify:".into(), "https://open.spotify.com/".into());
    }
    (
        format!("spotify:search:{q}"),
        format!("https://open.spotify.com/search/{q}"),
    )
}

pub fn open(query: &str) -> bool {
    let (desktop, web) = links(query);
    [desktop, web].iter().any(|uri| unsafe {
        ShellExecuteW(
            null_mut(),
            windows_sys::core::w!("open"),
            wide(uri).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    })
}

fn is_spotify(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id.starts_with("spotifyab.spotifymusic_")
        || id == "spotify.exe"
        || id.ends_with("\\spotify.exe")
        || id == "spotify"
}
fn dispatch(cmd: Command) -> Result<bool> {
    let sessions = Sessions::RequestAsync()?.join()?.GetSessions()?;
    for i in 0..sessions.Size()? {
        let s = sessions.GetAt(i)?;
        if !is_spotify(&s.SourceAppUserModelId()?.to_string()) {
            continue;
        }
        return match cmd {
            Command::Previous => s.TrySkipPreviousAsync()?,
            Command::Toggle => s.TryTogglePlayPauseAsync()?,
            Command::Next => s.TrySkipNextAsync()?,
        }
        .join();
    }
    Ok(false)
}
pub fn control(cmd: Command) -> bool {
    unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return false;
        }
        let ok = dispatch(cmd).unwrap_or(false);
        RoUninitialize();
        ok
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_encodes_only_search_terms() {
        let (app, web) = links("A & B/夏");
        assert_eq!(app, "spotify:search:A%20%26%20B%2F%E5%A4%8F");
        assert_eq!(
            web,
            "https://open.spotify.com/search/A%20%26%20B%2F%E5%A4%8F"
        );
        assert_eq!(links(" ").0, "spotify:");
    }
    #[test]
    fn restrict_transport_to_spotify() {
        assert!(is_spotify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(is_spotify(r"C:\Apps\Spotify.exe"));
        assert!(!is_spotify("venava.exe"));
        assert!(!is_spotify("NotSpotify.exe"));
        assert!(!is_spotify("chrome.exe"));
    }
}
