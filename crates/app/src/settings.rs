//! Plain-text settings in %APPDATA%\RustMPC\settings.txt (key=value).

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Settings {
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub hwdec: String,
    pub subtitles_on: bool,
    pub sub_lang: String,
    pub window_x: i32,
    pub window_y: i32,
    pub window_w: i32,
    pub window_h: i32,
    pub maximized: bool,
    pub libmpv_path: String,
    pub last_folder: String,
    pub scroll_seek_secs: f64,
    pub library_grid: bool,
    pub library_sort: u8,
    pub subdl_api_key: String,
    pub subs_langs: String,
    pub subs_auto: bool,
    pub lyrics_auto: bool,
    /// Discord Rich Presence over the local Discord IPC pipe. Needs a
    /// Discord application ID (Client ID) set in `discord_app_id`.
    pub discord_rpc: bool,
    pub discord_app_id: String,
    // Options > Player > General (0.5.3d).
    pub new_player_each_file: bool,
    pub cover_art: bool,
    /// 0 = file name only, 1 = full path.
    pub title_bar_mode: u8,
    pub remember_file_position: bool,
    pub remember_window: bool,
    pub priority_above_normal: bool,
    // Options > User Interface (0.5.3e).
    pub seekbar_height: u8,
    pub show_chapter_marks: bool,
    /// 0 = Never, 1 = Always, 2 = Hover.
    pub time_on_seekbar: u8,
    pub show_video_preview: bool,
    /// false = above seekbar, true = below seekbar.
    pub preview_hover_below: bool,
    pub preview_width_pct: u8,
    pub status_video_info: bool,
    pub status_audio_info: bool,
    pub osd_font_size: u8,
    // Options > Mouse (0.5.3f). Action codes: 0 None, 1 Play/Pause,
    // 2 Fullscreen, 3 Player Menu, 4 Mute, 5 Stop, 6 Playlist,
    // 7 Previous, 8 Next.
    pub mouse_click: u8,
    pub mouse_double_click: u8,
    pub mouse_right_click: u8,
    pub mouse_middle_click: u8,
    pub mouse_x1_click: u8,
    pub mouse_x2_click: u8,
    /// 0 = Volume, 1 = Seek, 2 = None (video area).
    pub mouse_wheel: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            volume: 80.0,
            muted: false,
            speed: 1.0,
            hwdec: "d3d11va".into(),
            subtitles_on: true,
            sub_lang: String::new(),
            window_x: -1,
            window_y: -1,
            window_w: 1280,
            window_h: 720,
            maximized: false,
            libmpv_path: String::new(),
            last_folder: String::new(),
            scroll_seek_secs: 10.0,
            library_grid: true,
            library_sort: 0,
            subdl_api_key: String::new(),
            subs_langs: "en,id".into(),
            subs_auto: true,
            lyrics_auto: true,
            discord_rpc: true,
            discord_app_id: String::new(),
            new_player_each_file: false,
            cover_art: true,
            title_bar_mode: 0,
            remember_file_position: true,
            remember_window: true,
            priority_above_normal: false,
            seekbar_height: 16,
            show_chapter_marks: true,
            time_on_seekbar: 2,
            show_video_preview: true,
            preview_hover_below: false,
            preview_width_pct: 25,
            status_video_info: true,
            status_audio_info: true,
            osd_font_size: 18,
            mouse_click: 1,
            mouse_double_click: 2,
            mouse_right_click: 3,
            mouse_middle_click: 0,
            mouse_x1_click: 0,
            mouse_x2_click: 0,
            mouse_wheel: 0,
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("RUSTMPC_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(appdata).join("RustMPC")
}

fn settings_path() -> PathBuf {
    config_dir().join("settings.txt")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(settings_path()) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "volume" => s.volume = v.parse().unwrap_or(s.volume),
                "muted" => s.muted = v == "yes",
                "speed" => s.speed = v.parse().unwrap_or(s.speed),
                "hwdec" => s.hwdec = v.into(),
                "subtitles_on" => s.subtitles_on = v == "yes",
                "sub_lang" => s.sub_lang = v.into(),
                "window_x" => s.window_x = v.parse().unwrap_or(-1),
                "window_y" => s.window_y = v.parse().unwrap_or(-1),
                "window_w" => s.window_w = v.parse().unwrap_or(1280),
                "window_h" => s.window_h = v.parse().unwrap_or(720),
                "maximized" => s.maximized = v == "yes",
                "libmpv_path" => s.libmpv_path = v.into(),
                "last_folder" => s.last_folder = v.into(),
                "scroll_seek_secs" => s.scroll_seek_secs = v.parse().unwrap_or(10.0),
                "library_grid" => s.library_grid = v == "yes",
                "library_sort" => s.library_sort = v.parse().unwrap_or(0),
                "subdl_api_key" => s.subdl_api_key = v.into(),
                "subs_langs" => s.subs_langs = v.into(),
                "subs_auto" => s.subs_auto = v == "yes",
                "lyrics_auto" => s.lyrics_auto = v == "yes",
                "discord_rpc" => s.discord_rpc = v == "yes",
                "discord_app_id" => s.discord_app_id = v.into(),
                "new_player_each_file" => s.new_player_each_file = v == "yes",
                "cover_art" => s.cover_art = v == "yes",
                "title_bar_mode" => s.title_bar_mode = v.parse().unwrap_or(0),
                "remember_file_position" => s.remember_file_position = v == "yes",
                "remember_window" => s.remember_window = v == "yes",
                "priority_above_normal" => s.priority_above_normal = v == "yes",
                "seekbar_height" => s.seekbar_height = v.parse().unwrap_or(16),
                "show_chapter_marks" => s.show_chapter_marks = v == "yes",
                "time_on_seekbar" => s.time_on_seekbar = v.parse().unwrap_or(2),
                "show_video_preview" => s.show_video_preview = v == "yes",
                "preview_hover_below" => s.preview_hover_below = v == "yes",
                "preview_width_pct" => s.preview_width_pct = v.parse().unwrap_or(25),
                "status_video_info" => s.status_video_info = v == "yes",
                "status_audio_info" => s.status_audio_info = v == "yes",
                "osd_font_size" => s.osd_font_size = v.parse().unwrap_or(18),
                "mouse_click" => s.mouse_click = v.parse().unwrap_or(1),
                "mouse_double_click" => s.mouse_double_click = v.parse().unwrap_or(2),
                "mouse_right_click" => s.mouse_right_click = v.parse().unwrap_or(3),
                "mouse_middle_click" => s.mouse_middle_click = v.parse().unwrap_or(0),
                "mouse_x1_click" => s.mouse_x1_click = v.parse().unwrap_or(0),
                "mouse_x2_click" => s.mouse_x2_click = v.parse().unwrap_or(0),
                "mouse_wheel" => s.mouse_wheel = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let dir = config_dir();
        let _ = std::fs::create_dir_all(&dir);
        let text = format!(
            "volume={}\nmuted={}\nspeed={}\nhwdec={}\nsubtitles_on={}\nsub_lang={}\nwindow_x={}\nwindow_y={}\nwindow_w={}\nwindow_h={}\nmaximized={}\nlibmpv_path={}\nlast_folder={}\nscroll_seek_secs={}\nlibrary_grid={}\nlibrary_sort={}\nsubdl_api_key={}\nsubs_langs={}\nsubs_auto={}\nlyrics_auto={}\ndiscord_rpc={}\ndiscord_app_id={}\nnew_player_each_file={}\ncover_art={}\ntitle_bar_mode={}\nremember_file_position={}\nremember_window={}\npriority_above_normal={}\nseekbar_height={}\nshow_chapter_marks={}\ntime_on_seekbar={}\nshow_video_preview={}\npreview_hover_below={}\npreview_width_pct={}\nstatus_video_info={}\nstatus_audio_info={}\nosd_font_size={}\nmouse_click={}\nmouse_double_click={}\nmouse_right_click={}\nmouse_middle_click={}\nmouse_x1_click={}\nmouse_x2_click={}\nmouse_wheel={}\n",
            self.volume,
            if self.muted { "yes" } else { "no" },
            self.speed,
            self.hwdec,
            if self.subtitles_on { "yes" } else { "no" },
            self.sub_lang,
            self.window_x,
            self.window_y,
            self.window_w,
            self.window_h,
            if self.maximized { "yes" } else { "no" },
            self.libmpv_path,
            self.last_folder,
            self.scroll_seek_secs,
            if self.library_grid { "yes" } else { "no" },
            self.library_sort,
            self.subdl_api_key,
            self.subs_langs,
            if self.subs_auto { "yes" } else { "no" },
            if self.lyrics_auto { "yes" } else { "no" },
            if self.discord_rpc { "yes" } else { "no" },
            self.discord_app_id,
            if self.new_player_each_file { "yes" } else { "no" },
            if self.cover_art { "yes" } else { "no" },
            self.title_bar_mode,
            if self.remember_file_position { "yes" } else { "no" },
            if self.remember_window { "yes" } else { "no" },
            if self.priority_above_normal { "yes" } else { "no" },
            self.seekbar_height,
            if self.show_chapter_marks { "yes" } else { "no" },
            self.time_on_seekbar,
            if self.show_video_preview { "yes" } else { "no" },
            if self.preview_hover_below { "yes" } else { "no" },
            self.preview_width_pct,
            if self.status_video_info { "yes" } else { "no" },
            if self.status_audio_info { "yes" } else { "no" },
            self.osd_font_size,
            self.mouse_click,
            self.mouse_double_click,
            self.mouse_right_click,
            self.mouse_middle_click,
            self.mouse_x1_click,
            self.mouse_x2_click,
            self.mouse_wheel,
        );
        // Preserve lines this build does not manage (e.g. a key added
        // by hand or by another version) instead of wiping them.
        let managed = [
            "volume", "muted", "speed", "hwdec", "subtitles_on", "sub_lang",
            "window_x", "window_y", "window_w", "window_h", "maximized",
            "libmpv_path", "last_folder", "scroll_seek_secs", "library_grid",
            "library_sort", "subdl_api_key", "subs_langs", "subs_auto", "lyrics_auto",
            "discord_rpc", "discord_app_id",
            "new_player_each_file", "cover_art", "title_bar_mode",
            "remember_file_position", "remember_window", "priority_above_normal",
            "seekbar_height", "show_chapter_marks", "time_on_seekbar",
            "show_video_preview", "preview_hover_below", "preview_width_pct",
            "status_video_info", "status_audio_info", "osd_font_size",
            "mouse_click", "mouse_double_click", "mouse_right_click",
            "mouse_middle_click", "mouse_x1_click", "mouse_x2_click", "mouse_wheel",
        ];
        let mut text = text;
        if let Ok(old) = std::fs::read_to_string(settings_path()) {
            for line in old.lines() {
                if let Some((k, _)) = line.split_once('=') {
                    if !managed.contains(&k.trim()) && !line.trim().is_empty() {
                        text.push_str(line);
                        text.push('\n');
                    }
                }
            }
        }
        let _ = std::fs::write(settings_path(), text);
    }
}

/// Find libmpv-2.dll: settings override, then next to the exe, then the
/// known bundle location on this PC (Stage 5 will pin our own build).
/// Returns an empty string when none of them exists; startup then shows
/// a clear error.
pub fn find_libmpv(settings: &Settings) -> String {
    if !settings.libmpv_path.is_empty() && std::path::Path::new(&settings.libmpv_path).exists() {
        return settings.libmpv_path.clone();
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("libmpv-2.dll");
            if candidate.exists() {
                return candidate.to_string_lossy().into_owned();
            }
        }
    }
    let bundle = r"L:\New folder\Compressed\RustMediaPlayer-windows\libmpv-2.dll";
    if std::path::Path::new(bundle).exists() {
        return bundle.into();
    }
    String::new()
}

/// Stable per-install identifier for LiriQo's X-Client-ID. Stored in
/// `<config>/client_id` and created with OS-seeded randomness; it is not
/// derived from the user name or the config path.
pub fn client_id() -> String {
    load_or_create_client_id(&config_dir())
}

fn load_or_create_client_id(dir: &std::path::Path) -> String {
    let path = dir.join("client_id");
    if let Ok(s) = std::fs::read_to_string(&path) {
        let s = s.trim().to_string();
        if !s.is_empty()
            && s.len() <= 64
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return s;
        }
    }
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    h.write_u128(nanos);
    h.write_u32(std::process::id());
    let id = format!("rustmpc-{:016x}", h.finish());
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&path, &id);
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_is_generated_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("rustmpc-client-id-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = load_or_create_client_id(&dir);
        assert!(a.starts_with("rustmpc-") && a.len() == 24, "{a}");
        let b = load_or_create_client_id(&dir);
        assert_eq!(a, b);
        assert_eq!(std::fs::read_to_string(dir.join("client_id")).unwrap().trim(), a);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
