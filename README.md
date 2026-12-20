# Venava · वेणव

Venava is a native Rust player for 64-bit Windows 11. Browse music from [Audius](https://docs.audius.co/api/), search by artist or song, or add folders of your own files. The compact player stays on top and can be dragged by its cover or title.

## Listening

- **Discover** shows weekly Audius trends, six moods, a featured mix and an archive of jazz portraits. Press Enter in the search field to search the online catalog. Playback depends on the provider, the uploader’s streaming permissions and your connection. A search can include remixes and covers.
- **Spotify Desktop** opens Spotify using its existing Windows sign-in. Type a song or artist and press Ctrl+Enter, or click Search Spotify in the sidebar. Choose a result in Spotify. The three small buttons under Spotify Desktop send previous, play/pause and next to Spotify’s [Windows media session](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager). Start a song in Spotify first. The main transport and dock control Venava. If the desktop app is unavailable, search can open the web player, which has its own controls.
- **Local music** reads metadata from folders you select. Venava indexes MP3, M4A, AAC, FLAC, WAV, WMA, Ogg and Opus files. Playback depends on installed Windows codecs. Add the same folder again to pick up new files. Existing entries are updated by path. Missing files are not automatically pruned.
- **Liked songs** and **Recent** collect songs from both sources. Play a song to queue the current list. The repeat control loops one track.
- **Dock** toggles a small always-on-top player. Right-click the dock or minimize the main window to send Venava to the notification area. Left-click its tray icon to restore, or right-click for transport controls and Quit. Closing the full window exits.
- Venava publishes track information, artwork and playback state to [Windows media controls](https://learn.microsoft.com/windows/uwp/audio-video-camera/system-media-transport-controls). Windows decides which controls appear on the lock screen.

| Shortcut | Action |
| --- | --- |
| Ctrl+F | Focus search or filter |
| Ctrl+Enter | Send the current search to Spotify Desktop |
| Ctrl+O | Add a folder |
| Ctrl+D | Toggle dock |
| Space | Play or pause |
| Left / Right | Seek five seconds |
| Ctrl+Left / Right | Previous or next track |
| Up / Down | Adjust volume |
| M / L | Toggle mute or like |
| Escape | Leave the dock or clear search |

## Storage and artwork

Venava keeps file paths, metadata, likes, recent plays and volume in `%LOCALAPPDATA%\Venava\library.json`. The first time you open Venava it reads the former Flay library if no Venava library exists. Saving writes only to the new location. Local file scans run on this PC. Discover contacts Audius for trends and the featured mix on launch. Enter submits an online search to Audius. Venava prepares stream addresses for the first result, the next track and a track you hover over. It keeps up to six temporary addresses in memory for four minutes. Audio plays on demand.

Ctrl+Enter sends the query to Spotify separately. Venava never requests your password or a Spotify token. The [Spotify Web API](https://developer.spotify.com/personal/documentation/web-api/tutorials/control-playback) can control playback on a device. [Spotify’s developer policy](https://developer.spotify.com/policy) limits integrating Spotify content with other streaming services. Spotify tracks stay in Spotify’s own queue and account.

The bundled [photographs and credits](assets/CREDITS.md) include William P. Gottlieb’s archival jazz portraits. Venava selects photos by artist and musical style, with a consistent fallback per song. It does not display unverified uploader artwork or embedded covers. No generated artwork is bundled.

## Development

Use a current stable Rust toolchain with the Windows x64 MSVC target, Visual Studio C++ build tools and the Windows SDK. The Windows GNU target also works with matching 64-bit MinGW tools. No browser runtime is needed. Windows N editions need the Media Feature Pack.

```powershell
cargo build --locked --release
.\target\release\venava.exe
```

The executable includes its assets. Redistribute the contents of the portable package together, including the icon and font licenses in [assets](assets/CREDITS.md).

Work on `development` and promote verified changes to `main`. Run the offline checks first. The second test command also uses the network, Windows media services and an audio device. Its player runs at zero volume.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked -- --ignored --test-threads=1 --nocapture
```

## Performance

The Win32 message loop sleeps while idle. Active playback updates the player bar twice per second. Tray mode stops that timer and releases scaled images. Input and resizing trigger redraws directly. Only visible rows are painted. WinHTTP requests and file scans run on worker threads. Windows MediaPlayer handles audio decoding and output.

For repeatable comparisons, use a release build and record display scale, window size, track, sampling duration and playback state. Compare working set and private bytes separately. Measure process CPU time divided by elapsed time for a single-core percentage. Divide that percentage by logical processor count for a machine-wide estimate.
