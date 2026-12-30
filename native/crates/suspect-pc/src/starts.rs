//! Whether this start got through (`guard.rs`): counted before anything opens the card, taken back after a minute of frames or at an end in order.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::guard::{Guard, Measures, Settings};

/// So long there have to be frames, with no pause between two of them longer than that.
const MINUTE: Duration = Duration::from_secs(60);
const PAUSE: Duration = Duration::from_secs(20);

/// Since when frames have come without a long pause.
#[derive(Default)]
struct Steady(Option<[Instant; 2]>);

impl Steady {
    /// Another one, `now`. How long that has gone on.
    fn frame(&mut self, now: Instant) -> Duration {
        let since = self.0.filter(|[_, last]| now.duration_since(*last) < PAUSE).map_or(now, |[since, _]| since);
        self.0 = Some([since, now]);
        now - since
    }
}

static GUARD: OnceLock<Guard> = OnceLock::new();
static STEADY: Mutex<Steady> = Mutex::new(Steady(None));
static THROUGH: AtomicBool = AtomicBool::new(false);
static WITHOUT: AtomicBool = AtomicBool::new(false);
/// What the kept shaders lie in, if this start leaves them out.
static LEFT_OUT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// What to tell the player as soon as there is a picture.
static TELL: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn done(what: &str, came: std::io::Result<()>) {
    if let Err(e) = came {
        tracing::warn!("the count of starts: {what}: {e}");
    }
}

/// This start begins, with the player's things in `data`: what it does differently.
pub(crate) fn begins(data: &Path) -> Measures {
    let guard = GUARD.get_or_init(|| Guard::of(data));
    let failed = guard.failed();
    let measures = guard.begins().unwrap_or_else(|e| {
        tracing::warn!("the count of starts is not kept: {e}");
        Measures::default()
    });
    if failed > 0 {
        tracing::warn!("{failed} starts in a row did not get through their first minute: {measures:?}");
    }
    WITHOUT.store(measures.without_cache, Relaxed);
    match measures.settings {
        Settings::Kept => {}
        Settings::Worked => tell("Your settings are those of the last start that worked, because the game crashed three times in a row. Yours are in \"settings-that-failed\".".into()),
        Settings::Delivered => tell("The settings are back at their defaults, because the game crashed four times in a row. Yours are in \"settings-that-failed\".".into()),
    }
    measures
}

pub(crate) fn guard() -> Option<&'static Guard> {
    GUARD.get()
}

pub(crate) fn tell(what: String) {
    TELL.lock().unwrap_or_else(PoisonError::into_inner).push(what);
}

/// Whether this start leaves out the kept shaders, which are in `files`. If it gets through without them, they are what was wrong, and go.
pub(crate) fn without_cache(files: impl FnOnce() -> Vec<PathBuf>) -> bool {
    let without = WITHOUT.load(Relaxed);
    if without {
        let files = files();
        let folder = files.first().and_then(|file| file.parent()).unwrap_or(Path::new(""));
        tracing::warn!("the kept shaders in {} are left out: the last two starts did not get through. If this one does, they are deleted and made anew", folder.display());
        tell("Two starts in a row crashed, so this one leaves out the kept shaders. It may stutter. The next start makes them anew.".into());
        *LEFT_OUT.lock().unwrap_or_else(PoisonError::into_inner) = files;
    }
    without
}

/// The window shows frames. (Asked every few seconds, on the thread that shows them: what goes to the disk does so beside it.)
pub(crate) fn frames() {
    for said in std::mem::take(&mut *TELL.lock().unwrap_or_else(PoisonError::into_inner)) {
        crate::panels::notice("Mars", said);
    }
    if THROUGH.load(Relaxed) || STEADY.lock().unwrap_or_else(PoisonError::into_inner).frame(Instant::now()) < MINUTE {
        return;
    }
    THROUGH.store(true, Relaxed);
    let through = || {
        let Some(guard) = GUARD.get() else { return };
        done("this one got through", guard.through());
        for file in std::mem::take(&mut *LEFT_OUT.lock().unwrap_or_else(PoisonError::into_inner)) {
            match std::fs::remove_file(&file) {
                Ok(()) => tracing::info!("{} is deleted: the game got through without it", file.display()),
                Err(e) => tracing::warn!("{} stays: {e}", file.display()),
            }
        }
        tracing::info!("this start got through its first minute: its settings are kept as ones that work");
    };
    let _ = std::thread::Builder::new().name("start got through".into()).spawn(through);
}

/// The game ends in order.
pub(crate) fn ended() {
    if let Some(guard) = GUARD.get() {
        done("this one ended in order", guard.ended());
    }
}

/// The card is lost: this start did not get through, however long it ran.
pub(crate) fn lost() {
    if let Some(guard) = GUARD.get() {
        done("the card was lost in this one", guard.lost());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_of_frames_is_one_without_a_long_pause() {
        let (began, mut steady) = (Instant::now(), Steady::default());
        let mut at = |seconds: u64| steady.frame(began + Duration::from_secs(seconds)).as_secs();
        assert_eq!([0, 5, 10, 25].map(&mut at), [0, 5, 10, 25]);
        // The game stood still for longer than anything in it takes: that is no steady run.
        assert_eq!([50, 60, 79, 98, 110].map(at), [0, 10, 29, 48, 60]);
    }
}
