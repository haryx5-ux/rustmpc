// System Media Transport Controls (SMTC): Windows media flyout, keyboard
// media keys, and lock-screen style controls for the main window.
//
// Event callbacks may run off the UI thread, so they never touch App or
// the player: they only PostMessageW a WM_SMTC_* message to the main
// window and main_proc executes the action on the UI thread.

use std::time::{Duration, Instant};

use windows::core::{factory, HSTRING};
use windows::Foundation::{EventRegistrationToken, TimeSpan, TypedEventHandler};
use windows::Media::{
    AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode, MediaPlaybackStatus,
    MediaPlaybackType,
    PlaybackPositionChangeRequestedEventArgs, PlaybackRateChangeRequestedEventArgs,
    ShuffleEnabledChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::WinRT::{
    ISystemMediaTransportControlsInterop, RoInitialize, RO_INIT_SINGLETHREADED,
};

use crate::win::{
    PostMessageW, HWND, WM_SMTC_BUTTON, WM_SMTC_RATE, WM_SMTC_REPEAT, WM_SMTC_SEEK,
    WM_SMTC_SHUFFLE,
};

// Button codes carried in WM_SMTC_BUTTON's wParam.
pub const BTN_PLAY: usize = 1;
pub const BTN_PAUSE: usize = 2;
pub const BTN_STOP: usize = 3;
pub const BTN_NEXT: usize = 4;
pub const BTN_PREVIOUS: usize = 5;
pub const BTN_FAST_FORWARD: usize = 6;
pub const BTN_REWIND: usize = 7;

/// Snapshot of playback state pushed to SMTC from the UI tick.
#[derive(Clone, PartialEq)]
pub struct SmtcState {
    /// SMTC visible at all (media loaded, or a playlist Play can start).
    pub enabled: bool,
    /// A file is loaded (not idle/Home).
    pub active: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub music: bool,
    pub position: f64,
    pub duration: f64,
    pub rate: f64,
    pub can_next: bool,
    pub can_prev: bool,
    pub shuffle: bool,
    /// 0 = none, 1 = repeat playlist, 2 = repeat one.
    pub repeat: u8,
}

#[derive(Default)]
pub struct Smtc {
    controls: Option<SystemMediaTransportControls>,
    button_token: Option<EventRegistrationToken>,
    seek_token: Option<EventRegistrationToken>,
    rate_token: Option<EventRegistrationToken>,
    shuffle_token: Option<EventRegistrationToken>,
    repeat_token: Option<EventRegistrationToken>,
    last: Option<SmtcState>,
    last_timeline: Option<Instant>,
}

fn ts(secs: f64) -> TimeSpan {
    let secs = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
    TimeSpan { Duration: (secs * 10_000_000.0) as i64 }
}

impl Smtc {
    /// Attach SMTC to the main window. Fail-open: any WinRT error leaves
    /// SMTC disabled and the player fully functional without it.
    pub fn init(&mut self, hwnd: HWND) {
        if self.controls.is_some() || hwnd.is_null() {
            return;
        }
        // Apartment-threaded WinRT for the UI thread. Ignored if COM is
        // already initialized (S_FALSE / RPC_E_CHANGED_MODE): activation
        // below is the real test.
        let _ = unsafe { RoInitialize(RO_INIT_SINGLETHREADED) };
        let Ok(interop) =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()
        else {
            return;
        };
        let Ok(controls) =
            (unsafe {
                interop.GetForWindow::<WinHwnd, SystemMediaTransportControls>(WinHwnd(
                    hwnd as isize,
                ))
            })
        else {
            return;
        };

        let target = hwnd as usize;
        let button_handler = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args {
                if let Ok(button) = args.Button() {
                    let code = if button == SystemMediaTransportControlsButton::Play {
                        BTN_PLAY
                    } else if button == SystemMediaTransportControlsButton::Pause {
                        BTN_PAUSE
                    } else if button == SystemMediaTransportControlsButton::Stop {
                        BTN_STOP
                    } else if button == SystemMediaTransportControlsButton::Next {
                        BTN_NEXT
                    } else if button == SystemMediaTransportControlsButton::Previous {
                        BTN_PREVIOUS
                    } else if button == SystemMediaTransportControlsButton::FastForward {
                        BTN_FAST_FORWARD
                    } else if button == SystemMediaTransportControlsButton::Rewind {
                        BTN_REWIND
                    } else {
                        0
                    };
                    if code != 0 {
                        unsafe { PostMessageW(target as HWND, WM_SMTC_BUTTON, code, 0) };
                    }
                }
            }
            Ok(())
        });
        self.button_token = controls.ButtonPressed(&button_handler).ok();

        let seek_handler = TypedEventHandler::<
            SystemMediaTransportControls,
            PlaybackPositionChangeRequestedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args {
                if let Ok(pos) = args.RequestedPlaybackPosition() {
                    let ms = (pos.Duration / 10_000).max(0) as isize;
                    unsafe { PostMessageW(target as HWND, WM_SMTC_SEEK, 0, ms) };
                }
            }
            Ok(())
        });
        self.seek_token = controls.PlaybackPositionChangeRequested(&seek_handler).ok();

        let rate_handler = TypedEventHandler::<
            SystemMediaTransportControls,
            PlaybackRateChangeRequestedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args {
                if let Ok(rate) = args.RequestedPlaybackRate() {
                    if rate.is_finite() && rate > 0.0 {
                        let milli = (rate * 1000.0).round() as usize;
                        unsafe { PostMessageW(target as HWND, WM_SMTC_RATE, milli, 0) };
                    }
                }
            }
            Ok(())
        });
        self.rate_token = controls.PlaybackRateChangeRequested(&rate_handler).ok();

        let shuffle_handler = TypedEventHandler::<
            SystemMediaTransportControls,
            ShuffleEnabledChangeRequestedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args {
                if let Ok(on) = args.RequestedShuffleEnabled() {
                    unsafe {
                        PostMessageW(target as HWND, WM_SMTC_SHUFFLE, usize::from(on), 0)
                    };
                }
            }
            Ok(())
        });
        self.shuffle_token = controls.ShuffleEnabledChangeRequested(&shuffle_handler).ok();

        let repeat_handler = TypedEventHandler::<
            SystemMediaTransportControls,
            AutoRepeatModeChangeRequestedEventArgs,
        >::new(move |_, args| {
            if let Some(args) = args {
                if let Ok(mode) = args.RequestedAutoRepeatMode() {
                    let code = if mode == MediaPlaybackAutoRepeatMode::List {
                        1usize
                    } else if mode == MediaPlaybackAutoRepeatMode::Track {
                        2usize
                    } else {
                        0usize
                    };
                    unsafe { PostMessageW(target as HWND, WM_SMTC_REPEAT, code, 0) };
                }
            }
            Ok(())
        });
        self.repeat_token = controls.AutoRepeatModeChangeRequested(&repeat_handler).ok();

        let _ = controls.SetIsEnabled(false);
        let _ = controls.SetPlaybackStatus(MediaPlaybackStatus::Stopped);
        self.controls = Some(controls);
        self.last = None;
        self.last_timeline = None;
    }

    /// Push the current state. Metadata/buttons/status only go out when
    /// they change; the timeline refreshes about once a second (and
    /// immediately after a seek jump), so the 100 ms UI tick stays cheap.
    pub fn sync(&mut self, state: &SmtcState) {
        let Some(controls) = self.controls.clone() else {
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
        if core_changed {
            self.apply_core(&controls, state);
        }
        let jumped = self
            .last
            .as_ref()
            .map(|last| (state.position - last.position).abs() > 2.5)
            .unwrap_or(false);
        let timeline_due = self
            .last_timeline
            .map(|at| at.elapsed() >= Duration::from_millis(900))
            .unwrap_or(true);
        if state.active
            && state.duration.is_finite()
            && state.duration > 0.0
            && (core_changed || jumped || timeline_due)
        {
            self.apply_timeline(&controls, state);
            self.last_timeline = Some(Instant::now());
        }
        self.last = Some(state.clone());
    }

    fn apply_core(&self, controls: &SystemMediaTransportControls, state: &SmtcState) {
        let seekable = state.active && state.duration.is_finite() && state.duration > 0.0;
        let _ = controls.SetIsEnabled(state.enabled);
        let _ = controls.SetIsPlayEnabled(state.enabled);
        let _ = controls.SetIsPauseEnabled(state.active);
        let _ = controls.SetIsStopEnabled(state.active);
        let _ = controls.SetIsNextEnabled(state.can_next);
        let _ = controls.SetIsPreviousEnabled(state.can_prev);
        let _ = controls.SetIsFastForwardEnabled(seekable);
        let _ = controls.SetIsRewindEnabled(seekable);
        let status = if state.playing {
            MediaPlaybackStatus::Playing
        } else if state.active {
            MediaPlaybackStatus::Paused
        } else {
            MediaPlaybackStatus::Stopped
        };
        let _ = controls.SetPlaybackStatus(status);
        let rate = if state.rate.is_finite() && state.rate > 0.0 {
            state.rate
        } else {
            1.0
        };
        let _ = controls.SetPlaybackRate(rate);
        let _ = controls.SetShuffleEnabled(state.shuffle);
        let repeat = match state.repeat {
            1 => MediaPlaybackAutoRepeatMode::List,
            2 => MediaPlaybackAutoRepeatMode::Track,
            _ => MediaPlaybackAutoRepeatMode::None,
        };
        let _ = controls.SetAutoRepeatMode(repeat);

        if let Ok(updater) = controls.DisplayUpdater() {
            if state.active {
                let _ = updater.SetAppMediaId(&HSTRING::from("RustMPC"));
                if state.music {
                    let _ = updater.SetType(MediaPlaybackType::Music);
                    if let Ok(props) = updater.MusicProperties() {
                        let _ = props.SetTitle(&HSTRING::from(state.title.as_str()));
                        let _ = props.SetArtist(&HSTRING::from(state.artist.as_str()));
                        let _ = props.SetAlbumTitle(&HSTRING::from(state.album.as_str()));
                    }
                } else {
                    let _ = updater.SetType(MediaPlaybackType::Video);
                    if let Ok(props) = updater.VideoProperties() {
                        let _ = props.SetTitle(&HSTRING::from(state.title.as_str()));
                        let _ = props.SetSubtitle(&HSTRING::from(state.artist.as_str()));
                    }
                }
            } else {
                let _ = updater.ClearAll();
            }
            let _ = updater.Update();
        }
    }

    fn apply_timeline(&self, controls: &SystemMediaTransportControls, state: &SmtcState) {
        let Ok(props) = SystemMediaTransportControlsTimelineProperties::new() else {
            return;
        };
        let pos = state.position.clamp(0.0, state.duration);
        let _ = props.SetStartTime(ts(0.0));
        let _ = props.SetEndTime(ts(state.duration));
        let _ = props.SetMinSeekTime(ts(0.0));
        let _ = props.SetMaxSeekTime(ts(state.duration));
        let _ = props.SetPosition(ts(pos));
        let _ = controls.UpdateTimelineProperties(&props);
    }

    /// Detach before the main window is destroyed.
    pub fn shutdown(&mut self) {
        let Some(controls) = self.controls.take() else {
            return;
        };
        if let Some(token) = self.button_token.take() {
            let _ = controls.RemoveButtonPressed(token);
        }
        if let Some(token) = self.seek_token.take() {
            let _ = controls.RemovePlaybackPositionChangeRequested(token);
        }
        if let Some(token) = self.rate_token.take() {
            let _ = controls.RemovePlaybackRateChangeRequested(token);
        }
        if let Some(token) = self.shuffle_token.take() {
            let _ = controls.RemoveShuffleEnabledChangeRequested(token);
        }
        if let Some(token) = self.repeat_token.take() {
            let _ = controls.RemoveAutoRepeatModeChangeRequested(token);
        }
        if let Ok(updater) = controls.DisplayUpdater() {
            let _ = updater.ClearAll();
            let _ = updater.Update();
        }
        let _ = controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
        let _ = controls.SetIsEnabled(false);
        self.last = None;
        self.last_timeline = None;
    }
}
