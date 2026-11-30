//! A spoken source that is usable before its model is.
//!
//! `Whisper::load` fetches 141 MiB on first run and reads it on every run.
//! Doing that where the port is constructed means it happens on the thread
//! the surfaces are being built on, before any window exists: srava shows
//! nothing at all until it finishes, which on a first run is a download and
//! on a slow network is indistinguishable from a hang.
//!
//! So the port is real immediately and the model arrives behind it. A chord
//! pressed before it is ready reports `GaveUp`, which the state tables
//! already abandon — the panel clears rather than showing anything, the
//! same outcome as a microphone that would not open, and a far better one
//! than a window that never appears.

use std::sync::{Arc, Mutex, PoisonError};

use srava_prompt_builder::{Emit, Heard, Speech};
use tracing::{info, warn};

use super::Spoken;

/// A spoken source whose model loads on a thread of its own.
pub struct Deferred {
    /// `None` until the model has loaded; stays `None` if it never does.
    ///
    /// An `Arc` inside, so the source is cloned out and the lock released
    /// before it is started or stopped: a report from inside `start` may
    /// reach back into this source.
    inner: Arc<Mutex<Option<Arc<Spoken>>>>,
}

impl core::fmt::Debug for Deferred {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Deferred")
            .field("ready", &self.is_ready())
            .finish_non_exhaustive()
    }
}

impl Deferred {
    /// Returns at once, and builds `build` on a background thread.
    ///
    /// `build` is what needs the model — it runs off this thread precisely
    /// because it is slow.
    pub fn loading(build: impl FnOnce() -> Option<Spoken> + Send + 'static) -> Self {
        let inner: Arc<Mutex<Option<Arc<Spoken>>>> = Arc::new(Mutex::new(None));
        let filling = Arc::clone(&inner);
        // If the thread cannot be spawned, the source simply stays unready
        // and every gesture reports `GaveUp`, which the state tables
        // abandon rather than show — a cleared panel, not a fatal startup.
        if std::thread::Builder::new()
            .name("srava-model-load".to_owned())
            .spawn(move || {
                if let Some(spoken) = build() {
                    *filling.lock().unwrap_or_else(PoisonError::into_inner) =
                        Some(Arc::new(spoken));
                    info!("the transcription model is ready");
                }
            })
            .is_err()
        {
            warn!("could not start the model-loading thread; srava cannot hear");
        }
        Self { inner }
    }

    /// Whether the model has finished loading.
    pub fn is_ready(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// The source, if it has loaded, cloned out so no lock is held while it
    /// runs.
    fn spoken(&self) -> Option<Arc<Spoken>> {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Speech for Deferred {
    fn start(&self, emit: Emit<Heard>) {
        if let Some(spoken) = self.spoken() {
            spoken.start(emit);
        } else {
            // Said plainly, because "nothing happened" is the one outcome a
            // person cannot tell from a broken microphone.
            warn!("the transcription model is not ready yet; this gesture cannot be heard");
            emit(Heard::GaveUp);
        }
    }

    fn stop(&self) {
        if let Some(spoken) = self.spoken() {
            spoken.stop();
        }
    }
}
