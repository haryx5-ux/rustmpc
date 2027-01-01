# RustMPC

![RustMPC](crates/app/assets/rustmpc.png)

**A sleek Windows media player in Rust, dedicated to cloning the MPC experience** —
MPC-class CPU and memory use, a modern glass UI, and playback that works out of
the box. No ffmpeg to install, nothing to configure: unzip and play.

> Beta (v0.5.0). Windows 10/11 x64 only. Expect rough edges; issues welcome.

## Why

Classic MPC players are still the efficiency benchmark: hardware decoding,
zero-copy presentation, an interface that costs nothing while a film plays.
RustMPC rebuilds that formula in Rust:

- **Zero-copy D3D11 hardware decoding** (DXVA2/software fallback) via libmpv's
  native video window — frames never touch system RAM or the UI.
- **Native Direct2D/DirectWrite overlay** — frameless glass title/control bars
  that repaint on demand only. No browser engine, no GPU UI framework.
- Measured on a 2016 AMD A12 iGPU laptop, 1080x1920 H.264 fullscreen:
  **~4.0% total CPU**, on par with MPC-BE on the same file, controls hidden
  or visible. Idle: 0% CPU.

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

## Download

Grab `rustmpc-<version>-x64.zip` from Releases, unzip anywhere, run
`rustmpc.exe`. The zip bundles `libmpv-2.dll` (LGPL build, see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)) — you may replace it with
any compatible libmpv build.

Also available in the **rustyfiles Add-on store** (Settings > Add-ons),
where updates and removal are managed for you.

## Build from source

Requirements: Rust (MSVC toolchain), Windows SDK (for `rc.exe`, icon embed).

```powershell
cargo build --release
```

The binary expects `libmpv-2.dll` beside it (or set `libmpv_path` in
settings). Release CI downloads a pinned LGPL libmpv build, verifies its
SHA-256, and packages the zip.

## Roadmap

- YouTube/online links and picture viewer (later phases)

## Privacy

RustMPC has no telemetry, no accounts, no self-update. The only network
requests it ever makes are subtitle searches/downloads (manual, or
auto-download on play if enabled), sent to SubDL (your own API key)
and SubtitleCat; they contain the file name / title and year only.
Lyrics lookups go to LRCLIB, LiriQo or KapanLagi Lirik with the track title/artist/album/duration.
Everything else stays on your machine. Removing it: delete the
folder; run `rustmpc.exe --uninstall` first to remove the "Open with"
registry entries. Settings in `%APPDATA%\RustMPC` remain unless you delete
them.

## License

MIT — see [LICENSE](LICENSE). Bundled libmpv is LGPL; see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
