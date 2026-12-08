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

- Search tracks, or paste a track, playlist, profile or `on.soundcloud.com` link
- Track header with a gradient taken from the artwork, and a waveform you can click to seek
- Previous/next, shuffle, repeat, volume. Shortcuts: Space and ←/→
- Sign in to see your feed, likes, playlists, followings and followers
- Like / unlike, add to playlist, create a new playlist
- Low resource usage: the UI only redraws when something changes, artwork is fetched small and the cache is capped

## Signing in

The app never asks for your SoundCloud password. It reuses the session from your browser:

1. Sign in to soundcloud.com in your browser.
2. Press **F12** → open the **Network** tab → type `api-v2` in the filter → reload the page with **F5**.
3. Click any request → **Headers** → **Request Headers** → copy the `authorization` value (`OAuth 2-...`).
4. In the app, click **Giriş yap** (Sign in) in the left panel and paste it.

The token is stored only on your computer (Windows: `%APPDATA%\rustcloud\session.json`, Linux: `~/.config/rustcloud/session.json`). Signing out deletes the file. The token grants full access to your account — don't share it with anyone.

## Limitations

- SoundCloud serves some tracks only as DRM-encrypted streams. These show up dimmed and marked "DRM · çalınamaz" (not playable).
- Tracks are downloaded into memory before playback, so multi-hour mixes can use hundreds of MB of RAM.
- The app uses SoundCloud's unofficial web API; if SoundCloud changes it, some features may break.
- The default font does not include Japanese/Korean/Chinese characters.
- The interface is currently in Turkish.

## Building from source

```
# Windows (MSVC) or Linux
cargo build --release
```

Linux dependencies: `sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev`

Diagnostics: `./RustCloud-linux-x64 --probe "query"` runs search, download, decode and seek, and prints the result to the terminal.

## License

[MIT](LICENSE)
