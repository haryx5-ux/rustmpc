# RustMPC

![RustMPC](crates/app/assets/rustmpc.png)

![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-blue)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange)
![Size](https://img.shields.io/badge/app%20exe-2.3%20MB-brightgreen)
![Version](https://img.shields.io/badge/version-0.5.4%20beta-yellow)
![License](https://img.shields.io/badge/license-MIT-green)

**A sleek, tiny Windows media player in Rust** — MPC-class CPU and memory use,
a modern glass UI, hardware decoding, and zero configuration bloat. The app
itself is one **2.3 MB** exe; the bundled `libmpv-2.dll` does the heavy media
work.

> Beta (v0.5.4). Windows 10/11 x64 only. Expect rough edges; issues welcome.

Windows **SMTC** (media flyout, media keys, taskbar/launcher status) works out of
the box. Optional **Discord Rich Presence** shows the playing title on your
Discord profile — see [Discord Rich Presence](#discord-rich-presence-optional).

## Screenshots

Video playback — frameless glass controls, seek bar, info chips, hardware
decode badge (D3D11VA):

![Video playback](screenshots/video.png)

Music mode — album art, tags, live synced lyrics, no separate video window:

![Music mode](screenshots/music.png)

## Tiny app, big engine

- **RustMPC.exe is only ~2.3 MB.** No Electron, no browser engine, no bundled
  codec pack, no installer.
- It needs **`libmpv-2.dll`** to play media. Two easy ways:
  1. **Use our zip release** — unzip it and keep `RustMPC.exe` and
     `libmpv-2.dll` in the **same folder**. That's it.
  2. **Point to your own libmpv** — keep `libmpv-2.dll` wherever you like
     (any compatible build) and set its path in `%APPDATA%\RustMPC\settings.txt`:

     ```ini
     libmpv_path=C:\path\to\libmpv-2.dll
     ```

  If `libmpv-2.dll` sits next to the exe, RustMPC finds it automatically.
  Without a DLL it shows a clear message instead of failing silently.

## Benchmark: RustMPC vs MPC-HC64

Measured on the same machine, same file, same conditions — fullscreen 1080p
H.264 playback with hardware decoding, muted, 20 s sampling after a 6 s settle:

| Metric | **RustMPC 0.5.3** | **MPC-HC64 2.8.5** (K-Lite Codec Pack) |
|---|---:|---:|
| Player exe size | **2.3 MB** | 14.2 MB |
| Time to main window | **~0.35 s** | ~1.19 s |
| CPU, fullscreen 1080p H.264 (all cores) | **~4.1 %** | ~4.7 % |
| Memory — working set | 208 MB | 205 MB |
| Memory — private bytes | **307 MB** | 376 MB |
| Threads | **41–42** | 45–46 |
| GDI / USER objects | **42 / 45** | 266 / 313 |
| Dropped frames | **0** | n/a |

Setup: AMD A12-9720P (4 threads, Radeon R7 iGPU), 1600×900 display, Windows 11,
1920×1080 H.264 video, `d3d11va` hardware decode. MPC-HC64 was launched with
`/new /play /mute /fullscreen`; RustMPC with `--mute --new-instance`.
The exe is tiny; the bundled LGPL `libmpv-2.dll` (104 MB) is what makes
playback possible. Full audit data and scripts:
[`docs/perf-audit-2027-01-02`](docs/perf-audit-2027-01-02) and
[`docs/PERF_AUDIT_STAGE0.md`](docs/PERF_AUDIT_STAGE0.md).

## Why

Classic MPC players are still the efficiency benchmark: hardware decoding,
zero-copy presentation, an interface that costs nothing while a film plays.
RustMPC rebuilds that formula in Rust on top of libmpv:

- **Zero-copy D3D11 hardware decoding** (DXVA2/software fallback) via libmpv's
  native video window — frames never touch system RAM or the UI.
- **Native Direct2D/DirectWrite overlay** — frameless glass title/control bars
  that repaint on demand only. No browser engine, no GPU UI framework.
- **Small and quiet** — 2.3 MB exe, no telemetry, no accounts, no self-update.

## Features

- Video + music playback, mixed playlists
- **Music mode**: audio files open on a now-playing screen with album art,
  title/artist/album tags and format info. The **Music** tab (library,
  left nav, Home tile) lists songs with search, sort, grid/list and
  favorites; audio-only files skip the video output entirely
- **MPC playlist files**: `.mpcpl` (open, edit, save, save-as), `.m3u/.m3u8`,
  `.pls` — per-item subtitles attached, missing files marked and skipped
- Full playlist panel: multi-select, shuffle, sort, copy/paste (files or text),
  move, remove, add containing folder, item properties, save thumbnail
- Repeat button cycles: off / repeat playlist / repeat one / shuffle
- **Library** (Ctrl+L): picked-folder scan with a cached index (nothing is
  scanned until you add a folder), grid/list with shell thumbnails, search,
  favorites, Continue tab with resume positions, sort by name / newest /
  recently played / duration / size. Playing from the library queues the
  current view, so Next/Prev walk it in order
- **MPC-style right-click menu**: File, Play/Pause, Stop, Repeat, Playback
  Rate, Full Screen, Zoom, Video Frame, Navigate, Favorites, Audio/Subtitle
  Track, Volume, View, Options, Exit (not-yet-available entries are marked
  Soon); panels open at the menu position
- **Seek preview**: hover or drag the seek bar to see the exact frame at
  that position, decoded by a lazy second instance that costs nothing idle
- **Subtitle download** (D key or Subtitles menu): searches SubDL and
  SubtitleCat, ranks by language and release-name match, saves the file
  beside your video and selects it. See below for the SubDL API key
- Subtitle/audio track + delay, chapters, aspect ratio, rotate, mirror,
  always-on-top, screenshot, frame step, playback speed
- Scroll on the seek bar seeks (step configurable, default 10 s);
  scroll on volume adjusts volume
- Taskbar overlay badge: green play / amber pause, like MPC
- Windows **SMTC**: media flyout, media keys and status in taskbar/launcher apps
- Optional **Discord Rich Presence**: playing title, artist/album or "Video",
  live progress timer, "Paused" state
- Windows "Open with" registration (per-user); `--uninstall` removes it
- Follows the rustyfiles appearance file (`look.json` accent) when installed
  as a rustyfiles add-on; otherwise uses the Windows accent colour
- Settings in `%APPDATA%\RustMPC\settings.txt`

## Subtitle download

Press **D** (or Subtitles > Download subtitles) while a video plays.
RustMPC searches two providers and shows ranked candidates; click one to
download it beside the video as `<name>.<lang>.srt` and select it.

- **SubtitleCat** works out of the box, no account needed.
- **SubDL** uses its official API and needs **your own free API key**
  (no key is bundled with RustMPC, and nobody else's quota is used):
  1. Create a free account at <https://subdl.com> and copy your API key
     from your account panel.
  2. Close RustMPC, open `%APPDATA%\RustMPC\settings.txt`, and set:

     ```ini
     subdl_api_key=YOUR_KEY_HERE
     subs_langs=en,id
     ```

  `subs_langs` is your language priority order (comma-separated ISO
  codes). The Settings panel shows whether a key is set.

**Lyrics on play** (Settings toggle, on by default): when a song
starts, RustMPC looks for a `.lrc` file beside it, otherwise fetches
time-synced lyrics from [LRCLIB](https://lrclib.net), then
[LiriQo](https://github.com/AlFarrizi-Studio/LiriQo) and
[KapanLagi Lirik](https://lirik.kapanlagi.com) for Indonesian songs
(all free, no API
key) using the track's title/artist/album/duration, shows them on the
music screen with the current line highlighted, and saves the `.lrc`
beside the song for offline use. Set `lyrics_auto=no` to disable.

**Auto-download on play** (Settings toggle, on by default): when a
movie/episode starts and no subtitle in your first language is embedded
or beside the file, RustMPC searches in the background, downloads the
best match and activates it — progress shows in the status pill above
the info chips. Turn it off in Settings, or set `subs_auto=no`.

## Discord Rich Presence (optional)

RustMPC can show what you are playing on your Discord profile. It talks to the
local Discord desktop client only (named pipe `discord-ipc-0..9`); nothing is
sent to the internet. It is **off until you add your own Discord application
ID** (a free 1-minute setup, like the SubDL key):

1. Open <https://discord.com/developers/applications> and click **New
   Application**. Name it `RustMPC` (that name is what Discord shows as
   "Playing …").
2. Copy the **Application ID** (a long number) from the General Information
   page.
3. Close RustMPC, open `%APPDATA%\RustMPC\settings.txt`, and set:

   ```ini
   discord_rpc=yes
   discord_app_id=YOUR_APPLICATION_ID
   ```

4. Start RustMPC and play something. Discord shows the title, the
   artist/album (or "Video"), a progress timer while playing, and "Paused"
   when paused. Turn it off with `discord_rpc=no`.

No images or uploaded assets are needed. If Discord is not running, the client
ID is empty, or Discord restarts, RustMPC keeps playing and reconnects quietly.

## Download

Grab `rustmpc-<version>-x64.zip` from Releases, unzip anywhere, run
`RustMPC.exe`. The zip bundles `libmpv-2.dll` (LGPL build, see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)) — keep it in the same
folder as `RustMPC.exe`. You may replace it with any compatible libmpv
build, or set `libmpv_path` in settings to use a DLL from another folder.

Also available in the **rustyfiles Add-on store** (Settings > Add-ons),
where updates and removal are managed for you.

## Build from source

Requirements: Rust (MSVC toolchain), Windows SDK (for `rc.exe`, icon embed).

```powershell
cargo build --release
```

The binary expects `libmpv-2.dll` beside it (or set `libmpv_path` in
settings). If `packaging/stage/libmpv-2.dll` is present in the repo,
`build.rs` copies it next to the built exe automatically. Release CI
downloads a pinned LGPL libmpv build, verifies its SHA-256, and packages
the zip.

## Roadmap

- YouTube/online links and picture viewer (later phases)

## Privacy

RustMPC has no telemetry, no accounts, no self-update. The only network
requests it ever makes are subtitle searches/downloads (manual, or
auto-download on play if enabled), sent to SubDL (your own API key)
and SubtitleCat; they contain the file name / title and year only.
Lyrics lookups go to LRCLIB, LiriQo or KapanLagi Lirik with the track
title/artist/album/duration.
Discord Rich Presence (when enabled with your own application ID) talks only
to the local Discord desktop client through its IPC pipe; it makes no network
requests.
Everything else stays on your machine. Removing it: delete the
folder; run `RustMPC.exe --uninstall` first to remove the "Open with"
registry entries. Settings in `%APPDATA%\RustMPC` remain unless you delete
them.

## License

MIT — see [LICENSE](LICENSE). Bundled libmpv is LGPL; see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
