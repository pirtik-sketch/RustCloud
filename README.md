<p align="center"><img src="assets/icon-256.png" width="96" alt="RustCloud"></p>

<h1 align="center">RustCloud</h1>

<p align="center">A lightweight, native SoundCloud and YouTube Music client written in Rust — no Electron, no Chromium, no webview.</p>

<p align="center"><img src="docs/home.jpg" width="100%" alt="RustCloud's home page with a song playing"></p>

> Not affiliated with or endorsed by SoundCloud, YouTube or Google. This is an unofficial client.

## Download

Grab the latest build from [**Releases**](https://github.com/pirtik-sketch/RustCloud/releases/latest):

- **Windows:** download `RustCloud-windows-x64.exe` and run it. No installer, single file.
- **Linux:** download `RustCloud-linux-x64`, make it executable with `chmod +x RustCloud-linux-x64`, then run it. Built on Ubuntu 22.04, so it needs glibc 2.35 or newer (Ubuntu 22.04+, Debian 12+, Fedora 36+).

Windows SmartScreen may show a warning because the executable is unsigned. Click **More info → Run anyway**.

## A quick look

<table>
<tr>
<td width="50%"><img src="docs/now-playing.jpg" alt="Now playing with a spinning record and word-by-word lyrics"><br><b>Now playing.</b> A record you can grab and turn, lyrics that fill in word by word</td>
<td width="50%"><img src="docs/themes.jpg" alt="Eight living themes"><br><b>Living themes.</b> Space, the sea, fireflies, autumn, snow, northern lights and more</td>
</tr>
<tr>
<td><img src="docs/swipe.jpg" alt="Swipe to discover"><br><b>Swipe to discover.</b> The best 15 seconds of new songs: right to like, left to pass</td>
<td><img src="docs/quiz.jpg" alt="A song quiz"><br><b>Quizzes from your likes.</b> Name the song, finish the lyric, or race your friends on their phones</td>
</tr>
<tr>
<td><img src="docs/hear.jpg" alt="Naming the song that plays elsewhere on the computer"><br><b>What's playing?</b> Names the song in a video, a game or the room and opens it here</td>
<td><img src="docs/skin.jpg" alt="The mini player in a classic skin"><br><b>Classic skins.</b> The mini player wears <code>.wsz</code> skins, equalizer and playlist included</td>
</tr>
<tr>
<td><img src="docs/phone.jpg" alt="The phone remote, lyrics and the quiz on phones"><br><b>Your phone joins in.</b> A remote, party requests and quiz answers in the phone's browser</td>
<td><img src="docs/share.jpg" alt="Three share cards"><br><b>Share cards.</b> A song or the lines you love as a story-sized picture</td>
</tr>
</table>

<sub>The songs, artists and covers in these pictures are made up.</sub>

## Features

### No account needed

- **One-click playlists:** the **+** on every track (or `Ctrl+D` for the one playing) adds it to your quick playlist, with an Undo right there. Right-click the **+** for your other playlists, or drag a track onto one
- Like tracks and follow artists inside the app; new tracks from the artists you follow land in your Feed
- Playlists: create, rename, reorder by dragging, delete (with Undo), export as CSV, save a SoundCloud playlist or your queue as a local copy. Any picture can be the cover: click it, or drop an image on the playlist's page
- **Tidy up quickly:** select many songs with `Ctrl` and `Shift`, drag them together, copy, cut and paste them between playlists, sort by title, artist, length, how often you play them or when you last did, and find the copies
- **Self-refreshing playlists:** pick a rule such as "most played" or "likes I forgot", narrow it down by date, length or words, and the list updates on its own
- **Notes on songs:** pin a few words to a song that means something; they show up when it plays
- **Suggestions under your own playlists:** tracks that go with the ones already there, one click to add
- Keep tracks or whole playlists offline inside the app
- Import a public Spotify or YouTube playlist link, a CSV/M3U file or a plain list of songs; matches are found on SoundCloud and you review them before saving
- Back up and restore playlists, likes and follows in one file (drop the file onto the window to restore)
- Everything above is stored only on your computer. Connecting a SoundCloud account is optional

### Your own files

- Add folders or single files (**Library → My files**, or drop them on the window): MP3, FLAC, M4A (AAC, Apple Lossless), Ogg Vorbis, WAV and AIFF. They live in the same playlists, queue, likes and stats as SoundCloud tracks, with effects, crossfade and waveforms
- Albums, tags and covers are read from the files (or from `cover.jpg` in the folder), lyrics from the tags or an `.lrc` next to the song. Folders are looked at again on every start; your files are never changed
- **Another upload:** when SoundCloud can't play a track here, the app looks for an open upload of the same song, or your own file of it, and plays that. You can also pick one yourself from the track's menu

### YouTube Music

- Switch between **SoundCloud** and **YouTube** at the top of the window; each has its own home page, explore page and search, and the app remembers your choice
- The YouTube side has its own layout: a sidebar with pages and your playlists (it folds to icons), a wide search box, song columns and shelves with arrows, a top result in search, big artist banners, and a player bar with the progress along its edge. The SoundCloud side keeps its own look
- A home page with moods, new albums, charts, moods and genres, album, artist and playlist pages, and search by songs, videos, albums, artists and playlists. No account or key needed
- Videos play as sound, like any song. Paste a YouTube or YouTube Music link into the search box to open it
- Songs from both places share your playlists, queue, likes, stats and offline copies, with the same effects, crossfade, lyrics and waveform
- Radio from any song, and similar songs when the queue ends

### Look

- Laid out like soundcloud.com: top bar with Home / Feed / Library and search, waveform cards, gradient banners, a right-hand column with likes, following and history
- The playing track's blurred cover drifts behind the window, the timeline is the track's waveform, corners are rounded. Prefer the old flat look? Pick **Classic SoundCloud** in Settings
- **32 themes**, each in dark and light: 21 of our own (Cloud, Space, Snow, Rain, Sunset, Aurora, Neon city, Ocean, Sakura, AMOLED…) and 11 well-known palettes (Catppuccin, Tokyo Night, Dracula, Nord, Rosé Pine, Gruvbox, Everforest, Kanagawa, One Dark, Solarized, Ayu). The gallery previews them live
- **Living themes:** stars and planets in Space, fish and light beams Under the sea, Fireflies over a meadow, leaves in Autumn, flakes and pine hills in Snow, petals in Sakura, northern lights in Aurora, drops running down the glass in Rain. Put any of them behind any theme, or turn them off
- **Idle scene:** step away while music plays and the clock, the cover and the lyrics fill the window in front of one of these scenes
- **New Year's Eve:** in the last hour of the year a countdown appears, and at midnight fireworks and a small look back at your year. Missed it? Type "new year" in the command palette
- **Make your own theme:** pick six colours, take them from the cover that's playing or let it surprise you, and send it to a friend as a short code
- Accent colours, an accent taken from the cover or from Windows, your own font, adjustable interface size
- **Now playing** screen (`Ctrl+P`, `F11` for full screen) with big artwork, lyrics, queue, related tracks and comments, in four looks: the cover, a **spinning record** you can grab and turn to seek, a poster, or lyrics only. The buttons fade away while the mouse rests
- **Lyrics** (`Ctrl+T`), synced line by line from [LRCLIB](https://lrclib.net), and **word by word** where the song has it: click a line to jump there, nudge the timing, search by hand when the match is wrong. Slowed and sped-up versions are retimed. Korean, Cyrillic and Greek lines show how they are read in Latin letters
- **Translated lyrics:** press "Translation" and every foreign line gets its translation underneath
- **Karaoke:** full-screen lyrics that fill in as they are sung, with the vocals turned down and a countdown in the gaps
- **Command palette** (`Ctrl+K`): pages, playlists, settings and actions from one box
- **Share cards:** turn a song, its cover on a record or a few lines of its lyrics into a story-sized or square picture, with a code that opens the song; save it or copy it straight into a chat
- Mini player (`Ctrl+M`), and a **corner pill** (`Ctrl+Shift+M`): a tiny strip with the cover, the controls and the lyric line being sung
- **Classic skins for the mini player:** drop a `.wsz` file on the window (there are thousands in the [Winamp Skin Museum](https://skins.webamp.org)) or use the one that comes with the app. The equalizer, the balance, the spectrum and the playlist all work
- Full-view visualizer, Turkish and English interface

### Sound

- **Equalizer from the bottom-right corner of the player** (`Ctrl+E`): drag the 10 bands on the curve, presets, your own saved presets, optional clipping guard, and a separate setting for each output device if you like (headphones, speakers)
- **Pick your headphones** from about 6,000 models and the sound is corrected for them (AutoEq's measurements, built into the app). Your own equalizer still works on top
- Speed and effects in the same panel: nightcore, slowed + reverb, 8D with its own spin speed, transpose without changing the tempo, vocal reduction, reverb
- **A sound of its own:** keep the speed, effects and equalizer for just this song; the next one plays as usual
- **Auto DJ:** finds the beat of both tracks, brings the next one in on the bar at the same tempo and swaps the bass halfway. Tracks that are too far apart, or have no clear beat, get a soft fade instead
- **Quieter when people talk:** the music goes down while someone speaks on Discord, Teams, Zoom, WhatsApp and the like, and comes back after (Windows). Only the loudness is read, nothing is recorded
- Left and right balance; gapless playback, crossfade up to 12 s, A-B repeat, skipping of silent endings. Pausing and skipping fade out softly
- Volume levelling so quiet and loud tracks play at the same loudness (-14 LUFS)
- **Ambience:** rain, a fireplace, wind, the sea, a summer night and vinyl crackle, mixed the way you like under the music or on their own
- Pick the output device, or follow the system default when you plug in headphones. Unplugging them pauses the music, and `Ctrl+O` goes from headphones to speakers and back
- Decoding and effects run about 0.8 s ahead on a high-priority thread, so playback stays smooth on a busy PC

### Phone, parties and streams

- **Phone remote:** press the phone icon at the top and scan the code with a phone on the same Wi-Fi. Play, skip, volume, seek, queue, search, your playlists and the lyrics open in the phone's browser; there is nothing to install
- **Party mode:** guests scan a second code and add songs from their own phones. The queue shows who added what, everyone gets a turn, and only you can skip or change the volume
- **Stream card:** the playing song with its cover on a clear background, as a browser source for OBS

### Discover

- **The Discover tab** keeps the games, the memories and everything below in one place
- **Swipe to discover:** new songs close to your taste, one card at a time, playing from their best 15 seconds. Swipe right to like, left to pass, take a swipe back
- **What's playing?** Names the song your computer is playing in a video, a game or a stream, or one the microphone hears, then opens it on SoundCloud. Only a fingerprint of the sound leaves your computer, never the recording
- **Other versions** of a song: slowed, sped up, remixes, live, acoustic, instrumentals and covers, in one tab
- **Hear the best part:** hold `Alt` over any song and its most striking 15 seconds play; press `Enter` to go on from there. What was playing comes back when you let go
- **Name that song:** a quiz from your likes. You hear one second, then a little more. Pick 10 to 50 questions or an endless game, go back to earlier songs, stop halfway and continue later
- **Finish the lyric:** the song stops right before a line and you pick what comes next
- **Race on phones:** everyone scans a code and answers on their own phone; quick answers score more
- **Your memories:** what you played on this day a month or a year ago, the first time you heard an artist, and badges you earn by listening
- Home shelves: quick picks, more of what you like, new from the artists you follow, SoundCloud's own selections, moods and genres
- Radio from any track, artist stations, autoplay that keeps going with similar tracks, and a smart shuffle that mixes similar tracks into your queue
- "Don't suggest this" for tracks and artists, and an option to hide explicit tracks
- Search with suggestions, or paste a track, playlist, profile or `on.soundcloud.com` link
- Track pages with timed comments, artist pages with Popular / Tracks / Albums / Playlists / Reposts / **Likes**

### Sets and long mixes

- **Set mode:** the tracklist is read from the description or a comment and becomes chapters on the waveform. See what is playing, skip between songs (`Shift+←` / `Shift+→`), add one of them to your playlist or turn the whole set into one
- Sets, mixes and podcasts over 10 minutes pick up where you left off
- Timed comments float by above the player when their moment comes (can be turned off)

### Desktop

- Back and forward with the **side buttons of your mouse** or `Alt+←` / `Alt+→`; every page reopens where you left it
- **Listen together** with friends on the same network or VPN: share a code, everyone hears the same moment (each person streams the track themselves; for YouTube songs everyone needs 0.14 or newer)
- **Search from anywhere:** a global shortcut opens a small search box over whatever you are doing, even a game; type, press `Enter`, and it is gone again (Windows; on Linux, bind `RustCloud --search` to a key)
- **Focus:** work and break rounds, where the music can rest on breaks too, with a record of your days. **Fall asleep:** the music fades slowly, and the rain can keep going for a while
- **Wake up to music:** an alarm that fades in the playlist you choose, on the days you pick, with snooze. If the music can't be reached it rings bells. On Windows it can wake a sleeping computer when the power settings allow it
- Media keys and the system media overlay (Windows SMTC, Linux MPRIS); on Windows also global shortcuts that work inside games (three sets to choose from), tray playback and start with your computer
- On Windows: previous / play / next / like buttons on the taskbar preview, and notifications when the track changes or an artist you follow puts out something new (notifications work on Linux too)
- Last.fm and ListenBrainz scrobbling, Discord "Listening to" status, listening stats kept on your computer, with a calendar of the last 12 months
- **Year in review:** minutes, top artists and tracks, your busiest day; save it as a story-sized picture in your theme's colours or turn it into a playlist. Counts only what you played in RustCloud
- HTTP or SOCKS5 proxy, sleep timer, in-app updates
- Picks up where you left off: the last queue and position come back on start. "Up next" shows which playlist or page the music is playing from, and takes you back there
- Low resource usage: artwork is fetched small, caches are capped, and the moving background pauses while the window is in the back (or turn it off in Settings)

### Shortcuts

| Keys | Action | Keys | Action |
|---|---|---|---|
| `Ctrl+K` | Command palette | `Space` | Play / pause |
| `Ctrl+D` | Add the playing track to your playlist | `←` / `→` | Seek 10 s |
| `Ctrl+H` | Like the playing track | `Ctrl+←` / `Ctrl+→` | Previous / next track |
| `Ctrl+E` | Equalizer | `Ctrl+↑` / `Ctrl+↓` | Volume |
| `Ctrl+T` | Lyrics | `Ctrl+S` / `Ctrl+R` | Shuffle / repeat |
| `Ctrl+P` | Now playing | `Ctrl+B` | A-B repeat |
| `Ctrl+Q` | Up next | `Ctrl+M` / `Ctrl+Shift+M` | Mini player / corner pill |
| `Ctrl+O` | Next audio output | `Alt` + mouse over a song | Hear its best part |
| `Shift+←` / `Shift+→` | Previous / next song in a set, or 30 s | `F11` | Full screen |
| `Alt+←` / `Alt+→` or mouse side buttons | Back / forward | `Ctrl++` / `Ctrl+-` | Interface size |
| `/` | Search | `Ctrl` / `Shift` + click | Select several songs in a playlist |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy, cut, paste songs | `Ctrl+C` with nothing selected | Link of the playing song |

### Command line

Commands go to the RustCloud that is already open; starting it a second time just brings its window forward.

```
RustCloud song.mp3 "D:\Music\Album" https://soundcloud.com/…   open and play
RustCloud --play | --pause | --toggle | --next | --prev
RustCloud --volume 40 | +5 | -5
RustCloud --like | --add | --output | --status | --show | --quit
RustCloud --search        the small search box
RustCloud --hear          name the song that is playing
RustCloud --tray          start in the tray
RustCloud --new           open another one anyway
```

## Connecting your SoundCloud account (optional)

You don't need this to use the app. Connecting adds your account's likes, playlists, followings and feed. The app never asks for your SoundCloud password; it reuses the session from your browser:

1. Sign in to soundcloud.com in your browser.
2. Press **F12** → open the **Network** tab → type `api-v2` in the filter → reload the page with **F5**.
3. Click any request → **Headers** → **Request Headers** → copy the `authorization` value (`OAuth 2-...`).
4. In the app, open the person menu at the top right → **Connect SoundCloud (optional)** and paste it.

The token is stored only on your computer (Windows: `%APPDATA%\rustcloud\session.json`, Linux: `~/.config/rustcloud/session.json`). Signing out deletes the file. The token grants full access to your account — don't share it with anyone.

Likes and follows made in the app stay on your computer. SoundCloud's bot protection blocks write requests from apps, so with an account connected the app offers to open the page in your browser if you want them on SoundCloud too.

## Limitations

- SoundCloud serves some tracks only as DRM-encrypted streams. These stay in your lists, dimmed and marked "only on SoundCloud"; if no other upload is found, they open in your browser.
- Opus and WMA files can't be played yet.
- The alarm needs RustCloud to be running (the tray is fine).
- Tracks are downloaded into memory before playback, so multi-hour mixes can use hundreds of MB of RAM.
- Lyrics come from a community database, so many tracks have none, and live or remixed versions may need a manual search.
- Auto DJ works best with music that has a steady beat; live drummers and syncopated intros can fool it.
- Listening together, the phone remote and party mode work on the same network or VPN; there is no public server. The first time, Windows asks whether RustCloud may use the network: press Allow, otherwise the phone can't reach it.
- "What's playing?" asks the same service the Shazam app uses, without an official agreement; it may stop working one day. On Linux it needs PulseAudio or PipeWire (`parec`).
- Lyrics are translated by Google Translate, so while the translation is on, the lines of the playing song are sent there.
- The app uses the unofficial web APIs of SoundCloud and YouTube Music; if either changes, some features may break.
- YouTube Music plays in AAC at about 128 kbps. Age-restricted, members-only and live videos don't play, and there is no Google sign-in, so your YouTube library isn't shown.
- Chinese/Japanese/Korean titles need a CJK font installed on your system (Windows has one by default).

## Building from source

```
# Windows (MSVC) or Linux
cargo build --release
```

Linux dependencies: `sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev`

Diagnostics: `./RustCloud-linux-x64 --probe "query"` runs search, download, decode and seek, and prints the result to the terminal.

## Credits

Lyrics by [LRCLIB](https://lrclib.net). Headphone corrections by [AutoEq](https://github.com/jaakkopasanen/AutoEq) (MIT), from measurements by oratory1990, crinacle, Rtings and the others named next to each model in the app. Several ideas came from [aeri](https://github.com/grapedjuice/aeri), a native YouTube Music client, and from other music players written in Rust ([spotifast](https://github.com/crmne/spotifast), [hummingbird](https://github.com/hummingbird-player/hummingbird), [psst](https://github.com/jpochyla/psst), [ncspot](https://github.com/hrkfdn/ncspot), [spotify-player](https://github.com/aome510/spotify-player), [termusic](https://github.com/tramhao/termusic)); no code was taken from them.

The layout of classic skins was checked against [Webamp](https://github.com/captbaritone/webamp) (MIT); the built-in skin is our own drawing, and RustCloud is not affiliated with Winamp. The sound fingerprint follows the format explained by the [SongRec](https://github.com/marin-m/SongRec) project; no code was taken from it, and RustCloud is not affiliated with Shazam.

The well-known palettes belong to their authors: [Catppuccin](https://github.com/catppuccin/catppuccin), [Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme), [Dracula](https://draculatheme.com), [Nord](https://www.nordtheme.com), [Rosé Pine](https://rosepinetheme.com), [Gruvbox](https://github.com/morhetz/gruvbox), [Everforest](https://github.com/sainnhe/everforest), [Kanagawa](https://github.com/rebelot/kanagawa.nvim), [One Dark](https://github.com/atom/one-dark-ui), [Solarized](https://ethanschoonover.com/solarized), [Ayu](https://github.com/ayu-theme/ayu-colors).

## License

[MIT](LICENSE)
