# Venava · वेणव

Venava is a native Rust music player for 64-bit Windows 11 built for **minimal RAM/CPU usage**, real songs from original artists, real album cover art, and zero background Electron/browser apps.

## Features

- **Direct music catalog (zero accounts, zero API keys)**: Searches YouTube Music directly via WinHTTP and resolves direct M4A/AAC audio streams via `yt-dlp.exe`, playing natively inside Windows `MediaPlayer` (~30–60 MiB RAM, ~0% idle CPU). `yt-dlp.exe` exits immediately after returning each stream URL — nothing runs in the background while your music plays.
- **Real album cover art**: Downloaded asynchronously and cached in memory + `%LOCALAPPDATA%\Venava\art_cache\`.
- **Local music library**: Add folders of MP3, M4A, AAC, FLAC, WAV, WMA, Ogg, or Opus files for instant offline playback.
- **Cozy obsidian-dark UI**: Space Grotesk + Plus Jakarta Sans with tabular numerals, warm amber accents (`#f59b00`), system tray, always-on-top mini dock (`Ctrl+D`), and Windows media controls.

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

## Running

Keep `yt-dlp.exe` beside `Venava.exe` (included in `dist\Venava\`) or on your `PATH`.

## Build & Test

```powershell
cargo build --locked --release
cargo test --locked
```
