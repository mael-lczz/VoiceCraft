//! In-app playback of an audio file (meeting recordings) through `AVAudioPlayer`:
//! play, pause, seek, position and duration. Reads WAV and AAC (.m4a) alike.
//!
//! The player is driven from the UI thread; dropping it stops the sound.

use std::path::{Path, PathBuf};

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_avf_audio::AVAudioPlayer;
use objc2_foundation::{NSString, NSURL};

/// Errors from opening a file for playback.
#[derive(Debug, thiserror::Error)]
pub enum PlayerError {
    #[error("cannot open the file")]
    Open,
}

/// One audio file loaded for playback.
#[derive(Debug)]
pub struct AudioPlayer {
    path: PathBuf,
    inner: Retained<AVAudioPlayer>,
}

impl AudioPlayer {
    /// Loads `path`, ready to play from the start (not playing yet).
    pub fn open(path: &Path) -> Result<Self, PlayerError> {
        let path_str = path.to_str().ok_or(PlayerError::Open)?;
        if !path.is_file() {
            return Err(PlayerError::Open);
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(path_str));
        // SAFETY: `url` is a valid file URL; failure comes back as an NSError.
        let inner =
            unsafe { AVAudioPlayer::initWithContentsOfURL_error(AVAudioPlayer::alloc(), &url) }
                .map_err(|_| PlayerError::Open)?;
        // SAFETY: plain message send on a valid player.
        unsafe { inner.prepareToPlay() };
        Ok(Self {
            path: path.to_path_buf(),
            inner,
        })
    }

    /// The file being played.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Starts or resumes playback. Returns false if it could not start.
    pub fn play(&self) -> bool {
        // SAFETY: plain message send on a valid player.
        unsafe { self.inner.play() }
    }

    /// Pauses; `play` resumes from the same point.
    pub fn pause(&self) {
        // SAFETY: plain message send on a valid player.
        unsafe { self.inner.pause() }
    }

    /// True while sound is coming out (false when paused or finished).
    pub fn is_playing(&self) -> bool {
        // SAFETY: plain message send on a valid player.
        unsafe { self.inner.isPlaying() }
    }

    /// Length of the file, in seconds.
    pub fn duration(&self) -> f64 {
        // SAFETY: plain message send on a valid player.
        let d = unsafe { self.inner.duration() };
        if d.is_finite() { d.max(0.0) } else { 0.0 }
    }

    /// Current position, in seconds (back to 0 once the file has played to the end).
    pub fn position(&self) -> f64 {
        // SAFETY: plain message send on a valid player.
        let p = unsafe { self.inner.currentTime() };
        if p.is_finite() { p.max(0.0) } else { 0.0 }
    }

    /// Moves to `secs` (clamped to the file), keeping the playing/paused state.
    pub fn seek(&self, secs: f64) {
        let target = secs.clamp(0.0, self.duration());
        // SAFETY: plain message send on a valid player with a value inside the file.
        unsafe { self.inner.setCurrentTime(target) }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        // SAFETY: plain message send on a valid player.
        unsafe { self.inner.stop() }
    }
}
