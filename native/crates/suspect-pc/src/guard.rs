//! What a start does differently after some that did not get through ("After a crash" in docs/PC_SYSTEM.md). The game counts a start before it opens the
//! card, and takes the count back once it ran for a minute, or when it ends in order. (The launcher has this file too, for what Rage Mode leaves out.)
//!
//! | starts in a row that did not get through | the next one |
//! |---|---|
//! | 1 | Rage Mode, if it is on, leaves out one part more from then on |
//! | 2 | the kept shaders are left out |
//! | 3 | the settings are those of the last start that got through; the others are put aside |
//! | 4 | the settings are as delivered; the others are put aside |
//! | more | nothing further: it is not the settings, and what the player sets since then stays |
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// In the title's data folder, beside the settings.
const COUNT: &str = "starts-that-failed.txt";
const WORKED: &str = "settings-that-worked";
const FAILED: &str = "settings-that-failed";
/// What is kept of settings.
const FILES: [&str; 3] = ["settings.ini", "menu_style.ini", "mars.ini"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Settings {
    #[default]
    Kept,
    /// Those of the last start that got through.
    Worked,
    Delivered,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Measures {
    pub(crate) rage_lower: bool,
    pub(crate) without_cache: bool,
    pub(crate) settings: Settings,
}

impl Measures {
    /// Of so many starts in a row.
    pub(crate) fn after(failed: u32) -> Measures {
        let settings = match failed {
            3 => Settings::Worked,
            4 => Settings::Delivered,
            _ => Settings::Kept,
        };
        Measures { rage_lower: failed >= 1, without_cache: failed >= 2, settings }
    }
}

pub(crate) struct Guard(PathBuf);

impl Guard {
    pub(crate) fn of(data: &Path) -> Guard {
        Guard(data.to_owned())
    }

    /// Starts in a row that did not get through.
    pub(crate) fn failed(&self) -> u32 {
        fs::read_to_string(self.0.join(COUNT)).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0)
    }

    /// A start begins: what it does differently. The settings are in their place when this returns.
    pub(crate) fn begins(&self) -> io::Result<Measures> {
        let failed = self.failed();
        // (First of all: whatever goes wrong from here on is this start's.)
        self.counts(failed.saturating_add(1))?;
        let mut measures = Measures::after(failed);
        let worked = self.0.join(WORKED);
        if measures.settings == Settings::Worked && !FILES.iter().any(|name| worked.join(name).is_file()) {
            measures.settings = Settings::Kept;
        }
        if measures.settings != Settings::Kept {
            for name in FILES {
                self.put_aside(name)?;
                let good = worked.join(name);
                if measures.settings == Settings::Worked && good.is_file() {
                    replace(&self.0.join(name), &fs::read(good)?)?;
                }
            }
        }
        Ok(measures)
    }

    /// It ran for a minute: its settings are the ones that work.
    pub(crate) fn through(&self) -> io::Result<()> {
        let kept = FILES.iter().try_for_each(|name| {
            let to = self.0.join(WORKED).join(name);
            match fs::read(self.0.join(name)) {
                Ok(now) if fs::read(&to).is_ok_and(|before| before == now) => Ok(()),
                Ok(now) => replace(&to, &now),
                Err(e) if e.kind() == io::ErrorKind::NotFound => gone(&to),
                Err(e) => Err(e),
            }
        });
        self.ended().and(kept)
    }

    /// It ended in order, or never began.
    pub(crate) fn ended(&self) -> io::Result<()> {
        gone(&self.0.join(COUNT))
    }

    /// The card was lost, however long it ran: the next start counts this one as failed.
    pub(crate) fn lost(&self) -> io::Result<()> {
        if self.failed() == 0 { self.counts(1) } else { Ok(()) }
    }

    fn counts(&self, failed: u32) -> io::Result<()> {
        replace(&self.0.join(COUNT), failed.to_string().as_bytes())
    }

    /// The player's file goes to those that failed, unless it is one of those that worked. (None that is there already is written over.)
    fn put_aside(&self, name: &str) -> io::Result<()> {
        let from = self.0.join(name);
        let text = match fs::read(&from) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if fs::read(self.0.join(WORKED).join(name)).is_ok_and(|good| good == text) {
            return gone(&from);
        }
        let free = |n: u32| self.0.join(FAILED).join(if n == 1 { name.to_owned() } else { format!("{name}.{n}") });
        let to = (1..).map(free).find(|to| !to.exists()).expect("one of so many");
        fs::create_dir_all(self.0.join(FAILED))?;
        fs::rename(from, to)
    }
}

/// A file whole or not at all: beside its place, and then into it.
fn replace(to: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = to.with_extension("new");
    let mut file = fs::File::create(&new)?;
    file.write_all(bytes).and_then(|()| file.sync_all())?;
    drop(file);
    fs::rename(new, to)
}

fn gone(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// How many of its parts Rage Mode leaves out, and with which card and driver that was found out.
const LESS: &str = "rage-leaves-out.txt";

impl Guard {
    /// How many of Rage Mode's parts are left out. With another card or driver they all have another try. (`driver`: `None` is whichever.)
    pub(crate) fn less(&self, driver: Option<&str>) -> usize {
        let Ok(text) = fs::read_to_string(self.0.join(LESS)) else { return 0 };
        let Some((parts, with)) = text.trim_end().split_once(' ') else { return 0 };
        if driver.is_some_and(|driver| driver != with) { 0 } else { parts.parse().unwrap_or(0) }
    }

    pub(crate) fn leaves_out(&self, parts: usize, driver: &str) -> io::Result<()> {
        replace(&self.0.join(LESS), format!("{parts} {driver}\n").as_bytes())
    }

    /// The player changed one of its rows: all of what is on is tried again.
    #[allow(dead_code, reason = "the launcher's: its rows are changed there")]
    pub(crate) fn tries_all(&self) -> io::Result<()> {
        gone(&self.0.join(LESS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_rage_mode_leaves_out_stays_out_until_the_driver_or_a_row_changes() {
        let d = Data::new("less");
        assert_eq!((d.1.less(Some("RX 6900 XT 32.0.1")), d.1.less(None)), (0, 0));
        d.1.leaves_out(2, "RX 6900 XT 32.0.1").unwrap();
        assert_eq!([Some("RX 6900 XT 32.0.1"), None, Some("RX 6900 XT 32.0.2"), Some("")].map(|driver| d.1.less(driver)), [2, 2, 0, 0]);
        d.1.leaves_out(1, "RX 6900 XT 32.0.2").unwrap();
        assert_eq!(d.1.less(None), 1);
        d.1.tries_all().unwrap();
        d.1.tries_all().unwrap();
        assert_eq!(d.1.less(None), 0);
        d.set(LESS, "many of them\n");
        assert_eq!(d.1.less(None), 0);
    }

    struct Data(PathBuf, Guard);

    impl Data {
        fn new(name: &str) -> Data {
            let at = std::env::temp_dir().join(format!("mars-guard-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&at);
            fs::create_dir_all(&at).unwrap();
            let guard = Guard::of(&at);
            Data(at, guard)
        }
        fn set(&self, file: &str, text: &str) {
            fs::write(self.0.join(file), text).unwrap();
        }
        fn has(&self, file: &str) -> Option<String> {
            fs::read_to_string(self.0.join(file)).ok()
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn each_failure_in_a_row_takes_one_measure_more() {
        let all = [0, 1, 2, 3, 4, 5, 50].map(Measures::after);
        assert_eq!(all.map(|m| m.rage_lower), [false, true, true, true, true, true, true]);
        assert_eq!(all.map(|m| m.without_cache), [false, false, true, true, true, true, true]);
        use Settings::*;
        assert_eq!(all.map(|m| m.settings), [Kept, Kept, Kept, Worked, Delivered, Kept, Kept]);
    }

    #[test]
    fn a_start_that_got_through_or_ended_in_order_is_forgotten() {
        let d = Data::new("forgotten");
        assert_eq!(d.1.begins().unwrap(), Measures::default());
        assert_eq!(d.1.failed(), 1, "it counts until it says otherwise");
        assert!(d.1.begins().unwrap().rage_lower);
        assert_eq!(d.1.failed(), 2);
        d.1.through().unwrap();
        assert_eq!((d.1.failed(), d.1.begins().unwrap()), (0, Measures::default()));
        d.1.ended().unwrap();
        d.1.ended().unwrap();
        assert_eq!(d.1.failed(), 0);
    }

    #[test]
    fn the_card_lost_after_an_hour_counts_too() {
        let d = Data::new("lost");
        d.1.begins().unwrap();
        d.1.through().unwrap();
        d.1.lost().unwrap();
        assert!(d.1.begins().unwrap().rage_lower);
        // Lost before it got through: it is one failure, not two.
        d.1.lost().unwrap();
        assert_eq!(d.1.failed(), 2);
    }

    #[test]
    fn the_settings_go_back_to_those_that_worked_and_then_to_none() {
        let d = Data::new("settings");
        d.set("settings.ini", "good");
        d.set("mars.ini", "rage_mode = 0");
        d.1.begins().unwrap();
        d.1.through().unwrap();
        d.set("settings.ini", "bad");
        d.set("menu_style.ini", "bad too");
        let starts: Vec<_> = (0..4).map(|_| d.1.begins().unwrap().settings).collect();
        assert_eq!(starts, [Settings::Kept, Settings::Kept, Settings::Kept, Settings::Worked]);
        assert_eq!((d.has("settings.ini").as_deref(), d.has("mars.ini").as_deref(), d.has("menu_style.ini")), (Some("good"), Some("rage_mode = 0"), None));
        // What the player had is put aside, not lost.
        assert_eq!([d.has("settings-that-failed/settings.ini"), d.has("settings-that-failed/menu_style.ini")], [Some("bad".into()), Some("bad too".into())]);
        assert_eq!(d.1.begins().unwrap().settings, Settings::Delivered);
        assert_eq!(FILES.map(|f| d.has(f)), [None, None, None]);
        // The player's own stay what was put aside: the second time there is nothing of theirs left to put there.
        assert_eq!(d.has("settings-that-failed/settings.ini").as_deref(), Some("bad"));
        assert_eq!(d.has("settings-that-worked/settings.ini").as_deref(), Some("good"));
    }

    /// Nothing ever worked: the third failure has nothing to go back to, and the settings stay until the fourth.
    #[test]
    fn without_any_that_worked_they_stay_a_while() {
        let d = Data::new("never");
        d.set("settings.ini", "mine");
        let starts: Vec<_> = (0..5).map(|_| (d.1.begins().unwrap().settings, d.has("settings.ini"))).collect();
        assert_eq!(starts[3], (Settings::Kept, Some("mine".into())));
        assert_eq!(starts[4], (Settings::Delivered, None));
        assert_eq!(d.has("settings-that-failed/settings.ini").as_deref(), Some("mine"));
    }

    #[test]
    fn a_count_nobody_can_read_is_none() {
        let d = Data::new("count");
        for text in ["", "what", "-3", "99999999999999999999"] {
            d.set(COUNT, text);
            assert_eq!(d.1.failed(), 0, "{text}");
        }
        d.set(COUNT, " 2\r\n");
        assert_eq!(d.1.failed(), 2);
    }
}
