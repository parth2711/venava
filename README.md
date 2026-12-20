# Venava · वेणव

Venava is a native Rust music player for 64-bit Windows 11 with a cozy dark interface, Space Grotesk + Plus Jakarta Sans typography, real Spotify album artwork, and Spotify Connect playback alongside your local music library.

## Listening

- **Spotify Premium (OAuth PKCE)**: Connect your personal Spotify Developer app once to search original artists, browse your real playlists, Liked Songs, and Recently Played, and view real album cover art right inside Venava.
  - Go to [developer.spotify.com/dashboard](https://developer.spotify.com/dashboard), create a free app, and add the redirect URI: `http://127.0.0.1:8888/callback`.
  - Paste the **Client ID** into Venava and click **Connect Spotify**. No client secret is required.
  - Playback runs through Spotify Connect on your active device (keep Spotify Desktop open in the background for audio).
- **Local music**: Add folders of MP3, M4A, AAC, FLAC, WAV, WMA, Ogg, or Opus files for offline playback via Windows MediaPlayer.
- **Liked songs**, **Recent**, and **Play queue** unify your listening controls.
- **Dock** (`Ctrl+D`) toggles a compact always-on-top player bar. Minimize to send Venava to the system tray.

| Shortcut | Action |
| --- | --- |
| Ctrl+F | Focus search or filter |
| Ctrl+O | Add a local folder |
| Ctrl+D | Toggle dock |
| Space | Play or pause |
| Left / Right | Seek five seconds |
| Ctrl+Left / Right | Previous or next track |
| Up / Down | Adjust volume |
| M / L | Toggle mute or like |
| Escape | Leave the dock or clear search |

## Storage

- `%LOCALAPPDATA%\Venava\library.json` stores your local library, local likes, history, and volume.
- `%LOCALAPPDATA%\Venava\spotify.json` stores your Spotify Client ID and OAuth tokens.
- `%LOCALAPPDATA%\Venava\art_cache\` caches downloaded album artwork on disk.

## Build & Test

```powershell
cargo build --locked --release
cargo test --locked
```
