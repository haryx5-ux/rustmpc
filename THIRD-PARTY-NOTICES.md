# Third-party notices

RustMPC itself is MIT licensed (see LICENSE). Release packages bundle one
third-party binary:

## libmpv-2.dll — LGPL

Playback is provided by libmpv (mpv) with FFmpeg statically linked, loaded
dynamically at runtime. The bundled DLL is the LGPL build published by
zhongfly/mpv-winbuild (asset `mpv-dev-lgpl-x86_64-20261231-git-26d96d4092.7z`,
SHA-256 `701a6a094c39c90fb9d85b6a5c01bf43f2f0b01529b8c5fc6e27ea8ceeaffbe7`):
mpv built with `-Dgpl=false` (LGPL-2.1-or-later) and FFmpeg built without
GPL parts with `--enable-version3`, so the DLL as a whole is distributed
under the GNU LGPL version 3 or later.

- mpv source: https://github.com/mpv-player/mpv
- FFmpeg source: https://ffmpeg.org/
- Build recipe: https://github.com/zhongfly/mpv-winbuild
- LGPL-3.0 text: https://www.gnu.org/licenses/lgpl-3.0.txt

You may replace `libmpv-2.dll` beside `rustmpc.exe` with your own compatible
build, or point `libmpv_path` in `%APPDATA%\RustMPC\settings.txt` elsewhere.
Modifying RustMPC for your own use with such a library, and reverse
engineering for debugging those modifications, are permitted (LGPL-3.0
section 4).

## Rust crates

The `windows` crate (MIT OR Apache-2.0) is used for Direct2D/DirectWrite
bindings. Everything else is the Rust standard library.
