//! Seek-preview frames: a second, muted, paused libmpv instance in a
//! hidden offscreen window decodes the exact frame at the hovered
//! seek position. Requests are debounced by the caller; the worker
//! keeps only the newest queued request. After a spell with no
//! requests the worker drops its libmpv instance and exits so the
//! second decoder's memory and threads are returned; the caller
//! respawns it on the next hover.

use rustmpc_engine::{HwMode, Player};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

/// Idle teardown delay: no preview request for this long and the
/// worker exits, releasing the preview mpv instance.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

pub struct PreviewReq {
    pub path: String,
    pub secs: f64,
}

pub struct PreviewFrame {
    pub path: String,
    pub secs: f64,
    pub w: u32,
    pub h: u32,
    pub pixels: Arc<Vec<u8>>, // BGRA, tightly packed
}

pub fn log(msg: &str) {
    if let Ok(path) = std::env::var("RUSTMPC_PREVIEW_LOG") {
        use std::io::Write;
        if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(fh, "{msg}");
        }
    }
}

pub fn spawn(
    libmpv_path: String,
    wid: isize,
) -> (Sender<PreviewReq>, Receiver<PreviewFrame>, std::thread::JoinHandle<()>) {
    let (tx, rx) = channel::<PreviewReq>();
    let (out_tx, out_rx) = channel::<PreviewFrame>();
    let join = std::thread::spawn(move || {
        let mut player: Option<Player> = None;
        let mut loaded: Option<String> = None;
        loop {
            let mut req = match rx.recv_timeout(IDLE_TIMEOUT) {
                Ok(req) => req,
                Err(RecvTimeoutError::Timeout) => {
                    log("idle exit");
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            log(&format!("req secs={} path={}", req.secs, req.path));
            // Keep only the newest request.
            while let Ok(newer) = rx.try_recv() {
                req = newer;
            }
            if player.is_none() {
                match Player::new(&libmpv_path, wid, HwMode::Software) {
                    Ok(p) => {
                        p.set_mute(true);
                        p.set_prop("pause", "yes");
                        p.set_prop("vf", "scale=320:-2");
                        p.set_prop("demuxer-max-bytes", "8MiB");
                        p.set_prop("demuxer-max-back-bytes", "4MiB");
                        player = Some(p);
                    }
                    Err(e) => { log(&format!("player err {e:?}")); break; }
                }
            }
            let p = player.as_mut().unwrap();
            log("player ok");
            if loaded.as_deref() != Some(req.path.as_str()) {
                let start = format!("start={:.3}", req.secs.max(0.0));
                p.cmd(&["loadfile", &req.path, "replace", "-1", &start]);
                loaded = Some(req.path.clone());
                // Wait for the first frame to land.
                for _ in 0..40 {
                    std::thread::sleep(Duration::from_millis(25));
                    if p.prop_f64("duration") > 0.0 && p.screenshot_raw().is_some() {
                        break;
                    }
                }
            } else {
                p.seek_keyframe(req.secs.max(0.0));
                std::thread::sleep(Duration::from_millis(90));
            }
            // The frame after a seek can lag a tick; retry briefly.
            let mut frame = None;
            for _ in 0..6 {
                frame = p.screenshot_raw();
                if frame.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            log(&format!("duration={} time={} frame={}", p.prop_f64("duration"), p.prop_f64("time-pos"), frame.is_some()));
            if let Some((w, h, pixels)) = frame {
                let _ = out_tx.send(PreviewFrame {
                    path: req.path,
                    secs: req.secs,
                    w,
                    h,
                    pixels: Arc::new(pixels),
                });
            }
        }
    });
    (tx, out_rx, join)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_exits_when_caller_drops_sender() {
        // Dropping the sender wakes recv_timeout with Disconnected, so the
        // worker thread (and its mpv, if it made one) can be joined.
        let (tx, _rx, join) = spawn(String::new(), 0);
        drop(tx);
        join.join().expect("preview worker exits on disconnect");
    }
}
