<p align="center"><img src="assets/icon-256.png" width="96" alt="RustCloud"></p>

<h1 align="center">RustCloud</h1>

<p align="center">A lightweight, native SoundCloud client written in Rust — no Electron, no Chromium, no webview.</p>

> Not affiliated with or endorsed by SoundCloud. This is an unofficial client.

## Download

Grab the latest build from [**Releases**](https://github.com/pirtik-sketch/RustCloud/releases/latest):

- **Windows:** download `RustCloud-windows-x64.exe` and run it. No installer, single file.
- **Linux:** download `RustCloud-linux-x64`, make it executable with `chmod +x RustCloud-linux-x64`, then run it.

Windows SmartScreen may show a warning because the executable is unsigned. Click **More info → Run anyway**.

## Features

- Layout modelled on soundcloud.com: dark top bar with Home / Feed / Library tabs and search, home shelves (more of what you like, recently played, likes, playlists, genres), a right-hand column with likes, following and listening history
- Feed and search results as waveform cards (click the waveform to seek), playlist and artist pages with the gradient banner and numbered track rows, Library tabs (Overview, Likes, Playlists, Following, Followers, History)
- Search tracks, or paste a track, playlist, profile or `on.soundcloud.com` link
- Sign in to browse your feed, likes, playlists, followings and followers; open any artist from a track
- Artist profiles like soundcloud.com: banner, avatar, verified badge, Spotlight, Popular tracks / Tracks / Albums / Playlists / Reposts tabs, follower counts, bio and links, plus an artist Station
- Local playlists kept on your computer: create, rename, delete, add from any track's menu, save a SoundCloud playlist or your queue as a local copy
- Picks up where you left off: the last queue and position come back on start
- Search suggestions while you type (arrow keys + Enter)
- Track pages with comments: timed comment avatars under the waveform, the comment at the playhead pops up, click a time to jump there (writing a comment opens SoundCloud in your browser)
- Gapless playback (the next track is fetched ~30 s early) and optional crossfade up to 12 s
- Playback speed 0.5x–2x (nightcore / slowed), from the player bar or Settings
- Disk cache of recently played tracks so they start instantly next time (size adjustable, can be cleared)
- Effects: slowed + reverb, nightcore, 8D audio (sound circling your head), reverb with room size, and a keep-pitch mode that changes only the tempo
- Smooth playback on busy PCs: decoding and effects run ~0.8 s ahead on a high-priority thread, so the audio callback only copies ready samples
- Listening stats: listening time, top artists and tracks, last 30 days and time-of-day charts (stored only on your computer)
- Last.fm scrobbling with your own API key
- In-app updates: downloads the new version and restarts, no browser needed
- "Next up" overlay with "Play next" / "Add to queue"; autoplay keeps going with similar tracks when the list ends
- Like, follow and add to playlist open the page on SoundCloud in your browser (SoundCloud's bot protection blocks write requests from apps); the app then refreshes your likes and follows
- Visualizer: full-view spectrum + oscilloscope, optional mini visualizer in the player bar
- 10-band equalizer with presets and preamp
- Media keys and the system media overlay (Windows SMTC, Linux MPRIS)
- Windows tray: keep playing when the window closes, start with your computer (in the window or the tray)
- Mini player (Ctrl+M), sleep timer, keyboard shortcuts, copy song link/title/artist
- Dark, light or system theme with accent colours; Turkish and English interface from your system language
- Update notice when a new release is out, Discord "Listening to" status
- Chinese, Japanese and Korean titles render using your system fonts
- Low resource usage: the UI only redraws when something changes, artwork is fetched small and the cache is capped

## Signing in

The app never asks for your SoundCloud password. It reuses the session from your browser:

1. Sign in to soundcloud.com in your browser.
2. Press **F12** → open the **Network** tab → type `api-v2` in the filter → reload the page with **F5**.
3. Click any request → **Headers** → **Request Headers** → copy the `authorization` value (`OAuth 2-...`).
4. In the app, click **Sign in** in the left panel and paste it.

The token is stored only on your computer (Windows: `%APPDATA%\rustcloud\session.json`, Linux: `~/.config/rustcloud/session.json`). Signing out deletes the file. The token grants full access to your account — don't share it with anyone.

## Limitations

- SoundCloud serves some tracks only as DRM-encrypted streams. These show up dimmed and marked "DRM · çalınamaz" (not playable).
- Tracks are downloaded into memory before playback, so multi-hour mixes can use hundreds of MB of RAM.
- The app uses SoundCloud's unofficial web API; if SoundCloud changes it, some features may break.
- Chinese/Japanese/Korean titles need a CJK font installed on your system (Windows has one by default).

## Building from source

```
# Windows (MSVC) or Linux
cargo build --release
```

Linux dependencies: `sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev`

Diagnostics: `./RustCloud-linux-x64 --probe "query"` runs search, download, decode and seek, and prints the result to the terminal.

## License

[MIT](LICENSE)
