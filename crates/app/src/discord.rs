//! Discord Rich Presence over the local Discord IPC pipe.
//!
//! Optional feature: set `discord_app_id` (a Discord application's
//! Client ID, created for free at discord.com/developers/applications)
//! in settings.txt. RustMPC then connects to the local Discord desktop
//! client's named pipe (`\\.\pipe\discord-ipc-0` .. `-9`) and sends
//! SET_ACTIVITY frames with the current title. Nothing goes to the
//! network from this module.
//!
//! Fail-open: if Discord is not running, the client ID is empty or
//! invalid, or the pipe closes, playback is not affected and the worker
//! retries quietly in the background.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::smtc::SmtcState;

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
/// Discord limits details/state to 128 characters.
const MAX_FIELD_CHARS: usize = 128;
/// Retry interval when Discord is not running or the pipe is closed.
const RETRY_EVERY: Duration = Duration::from_secs(10);
/// Re-send the same activity at most this often, so a Discord restart
/// while RustMPC is already playing gets the presence back.
const KEEPALIVE: Duration = Duration::from_secs(15);

/// What Discord shows: two text lines plus an optional timer.
#[derive(Clone, PartialEq, Debug)]
struct Activity {
    details: String,
    state: String,
    /// (start, end) Unix seconds; `end` is None when the duration is unknown.
    timestamps: Option<(i64, Option<i64>)>,
}

#[derive(Default)]
pub struct Discord {
    tx: Option<Sender<Cmd>>,
    join: Option<JoinHandle<()>>,
    started: bool,
    last: Option<SmtcState>,
    last_at: Option<Instant>,
}

enum Cmd {
    Update(SmtcState),
    Shutdown,
}

/// An application ID is a numeric Discord snowflake; reject anything
/// else so a bad settings line cannot produce a broken handshake.
fn valid_app_id(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_digit())
}

fn clip(s: &str) -> String {
    s.trim().chars().take(MAX_FIELD_CHARS).collect()
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn base_state(s: &SmtcState) -> String {
    if s.music {
        let artist = s.artist.trim();
        let album = s.album.trim();
        if !artist.is_empty() {
            artist.to_string()
        } else if !album.is_empty() {
            album.to_string()
        } else {
            "Music".to_string()
        }
    } else {
        "Video".to_string()
    }
}

impl Activity {
    /// Build the activity for a playback snapshot. `now_unix` is the
    /// current Unix time in seconds (passed in so tests are stable).
    fn from_smtc(s: &SmtcState, now_unix: i64) -> Option<Activity> {
        if !s.active {
            return None;
        }
        let mut title = clip(&s.title);
        if title.is_empty() {
            title = "RustMPC".into();
        }
        let base = clip(&base_state(s));
        let state = if s.playing {
            base
        } else {
            clip(&format!("Paused \u{b7} {base}"))
        };
        let timestamps = if s.playing && s.position.is_finite() {
            let pos = s.position.max(0.0);
            let start = now_unix - pos.round() as i64;
            let end = if s.duration.is_finite() && s.duration > 0.0 {
                Some(start + s.duration.round() as i64)
            } else {
                None
            };
            Some((start, end))
        } else {
            None
        };
        Some(Activity { details: title, state, timestamps })
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// `SET_ACTIVITY` frame payload. `activity` = None clears the presence.
fn set_activity_json(activity: Option<&Activity>, nonce: u64) -> String {
    let pid = std::process::id();
    match activity {
        None => format!(
            r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid}}},"nonce":"{nonce}"}}"#
        ),
        Some(a) => {
            let ts = match a.timestamps {
                Some((start, Some(end))) => {
                    format!(r#","timestamps":{{"start":{start},"end":{end}}}"#)
                }
                Some((start, None)) => format!(r#","timestamps":{{"start":{start}}}"#),
                None => String::new(),
            };
            format!(
                r#"{{"cmd":"SET_ACTIVITY","args":{{"pid":{pid},"activity":{{"details":{},"state":{},"instance":false{ts}}}}},"nonce":"{nonce}"}}"#,
                json_escape(&a.details),
                json_escape(&a.state),
            )
        }
    }
}

fn send_frame(file: &mut File, op: u32, payload: &[u8]) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(8 + payload.len());
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    file.write_all(&buf)?;
    file.flush()
}

/// Open the first available Discord IPC pipe and send the handshake.
fn connect(client_id: &str) -> Option<File> {
    let handshake = format!(r#"{{"v":1,"client_id":"{}"}}"#, client_id.trim());
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        let Ok(mut file) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if send_frame(&mut file, OP_HANDSHAKE, handshake.as_bytes()).is_ok() {
            return Some(file);
        }
    }
    None
}

fn worker(client_id: String, rx: Receiver<Cmd>) {
    let mut file: Option<File> = None;
    // Some(None) means "clear the presence".
    let mut latest: Option<Option<Activity>> = None;
    let mut dirty = false;
    let mut next_connect = Instant::now();
    let mut last_write: Option<Instant> = None;
    let mut nonce: u64 = 1;
    loop {
        let wait = if file.is_none() {
            next_connect
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(500))
        } else {
            Duration::from_millis(500)
        };
        match rx.recv_timeout(wait) {
            Ok(Cmd::Update(state)) => {
                let act = Activity::from_smtc(&state, now_unix());
                if latest.as_ref() != Some(&act) {
                    latest = Some(act);
                    dirty = true;
                }
            }
            Ok(Cmd::Shutdown) => {
                if let Some(f) = file.as_mut() {
                    let clear = set_activity_json(None, nonce);
                    let _ = send_frame(f, OP_FRAME, clear.as_bytes());
                    let _ = send_frame(f, OP_CLOSE, b"{}");
                }
                break;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        let now = Instant::now();
        let want_presence = matches!(latest, Some(Some(_)));
        if file.is_none() && want_presence && now >= next_connect {
            if let Some(f) = connect(&client_id) {
                file = Some(f);
                dirty = true;
                last_write = None;
            } else {
                next_connect = now + RETRY_EVERY;
            }
        }
        if file.is_some() {
            let keepalive_due = last_write
                .map(|t| t.elapsed() >= KEEPALIVE)
                .unwrap_or(true);
            if want_presence && (dirty || keepalive_due) {
                if let Some(act) = latest.as_ref().and_then(|a| a.as_ref()) {
                    let json = set_activity_json(Some(act), nonce);
                    let ok = file
                        .as_mut()
                        .map(|f| send_frame(f, OP_FRAME, json.as_bytes()).is_ok())
                        .unwrap_or(false);
                    if ok {
                        nonce = nonce.wrapping_add(1);
                        dirty = false;
                        last_write = Some(Instant::now());
                    } else {
                        file = None;
                        last_write = None;
                        next_connect = Instant::now() + RETRY_EVERY;
                    }
                }
            } else if !dirty && !want_presence {
                // Clear was requested while disconnected; nothing to send.
            }
        } else if dirty && !want_presence {
            dirty = false;
        }
    }
}

impl Discord {
    /// Start the background worker. Disabled when the toggle is off or
    /// no valid application ID is set.
    pub fn start(&mut self, enabled: bool, app_id: String) {
        if self.started {
            return;
        }
        self.started = true;
        if !enabled || !valid_app_id(&app_id) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
        let id = app_id.trim().to_string();
        let join = std::thread::Builder::new()
            .name("discord-rpc".into())
            .spawn(move || worker(id, rx));
        match join {
            Ok(j) => {
                self.tx = Some(tx);
                self.join = Some(j);
            }
            Err(_) => {
                self.tx = None;
            }
        }
    }

    /// Push the current playback snapshot. Only sends when the metadata,
    /// play state or a seek changed (not every tick).
    pub fn sync(&mut self, state: &SmtcState) {
        let Some(tx) = self.tx.as_ref() else {
            return;
        };
        let core_changed = match &self.last {
            None => true,
            Some(last) => {
                let mut a = last.clone();
                let mut b = state.clone();
                a.position = 0.0;
                b.position = 0.0;
                a != b
            }
        };
        let jumped = match (&self.last, self.last_at) {
            (Some(last), Some(at)) if state.active && state.playing => {
                let predicted = last.position + at.elapsed().as_secs_f64();
                (state.position - predicted).abs() > 2.0
            }
            (Some(last), _) => (state.position - last.position).abs() > 0.5,
            _ => false,
        };
        if core_changed || jumped {
            let _ = tx.send(Cmd::Update(state.clone()));
        }
        self.last = Some(state.clone());
        self.last_at = Some(Instant::now());
    }

    /// Clear the presence and stop the worker before exit.
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Cmd::Shutdown);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smtc(music: bool, playing: bool) -> SmtcState {
        SmtcState {
            enabled: true,
            active: true,
            playing,
            title: "ATB - Ecstasy".into(),
            artist: "ATB".into(),
            album: "Movin' Melodies".into(),
            music,
            position: 30.0,
            duration: 240.0,
            rate: 1.0,
            can_next: false,
            can_prev: false,
            shuffle: false,
            repeat: 0,
        }
    }

    #[test]
    fn app_id_must_be_numeric_snowflake() {
        assert!(valid_app_id("123456789012345678"));
        assert!(valid_app_id(" 123 "));
        assert!(!valid_app_id(""));
        assert!(!valid_app_id("abc"));
        assert!(!valid_app_id("123\"}"));
        assert!(!valid_app_id(&"1".repeat(33)));
    }

    #[test]
    fn json_escape_quotes_and_controls() {
        assert_eq!(json_escape("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(json_escape("line\nbreak"), r#""line\nbreak""#);
        assert_eq!(json_escape("\u{0001}x"), r#""\u0001x""#);
    }

    #[test]
    fn activity_lines_and_timestamps() {
        let s = smtc(true, true);
        let a = Activity::from_smtc(&s, 1_000).unwrap();
        assert_eq!(a.details, "ATB - Ecstasy");
        assert_eq!(a.state, "ATB");
        assert_eq!(a.timestamps, Some((970, Some(1210))));

        let paused = Activity::from_smtc(&smtc(true, false), 1_000).unwrap();
        assert_eq!(paused.state, "Paused \u{b7} ATB");
        assert_eq!(paused.timestamps, None);

        let video = Activity::from_smtc(&smtc(false, true), 1_000).unwrap();
        assert_eq!(video.state, "Video");

        let mut idle = s.clone();
        idle.active = false;
        assert!(Activity::from_smtc(&idle, 1_000).is_none());
    }

    #[test]
    fn activity_json_shape_and_clear() {
        let a = Activity::from_smtc(&smtc(true, true), 1_000).unwrap();
        let json = set_activity_json(Some(&a), 7);
        assert!(json.contains(r#""cmd":"SET_ACTIVITY""#));
        assert!(json.contains(r#""pid":"#));
        assert!(json.contains(r#""details":"ATB - Ecstasy""#));
        assert!(json.contains(r#""state":"ATB""#));
        assert!(json.contains(r#""timestamps":{"start":970,"end":1210}"#));
        assert!(json.contains(r#""nonce":"7""#));
        let clear = set_activity_json(None, 8);
        assert!(clear.contains(r#""args":{"pid":"#));
        assert!(!clear.contains(r#""activity""#));
    }

    #[test]
    fn long_fields_are_clipped() {
        let mut s = smtc(false, true);
        s.title = "\u{2603}".repeat(300);
        let a = Activity::from_smtc(&s, 1_000).unwrap();
        assert_eq!(a.details.chars().count(), MAX_FIELD_CHARS);
    }
}
