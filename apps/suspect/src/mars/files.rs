//! The files the settings are kept in, as the page names them: a letter for the file, then the key (`s:upscaler`). Only the lines of what was changed
//! are written; every other line stays as it is, comments too.

use std::io;
use std::path::{Path, PathBuf};

/// The sections of `settings.ini` (`native/`'s `settings/file.rs`), and TrueKeys' for the mouse.
const PICTURE: &str = "picture";
const UNTESTED: &str = "untested";
const MOUSE: &str = "mouse";
/// The launcher's own.
const OWN: &str = "mars.ini";

/// Where each file is.
pub(super) struct Files {
    /// `<data>\<title id>`: `settings.ini`, `menu_style.ini`, `mars.ini`.
    pub(super) data: PathBuf,
    pub(super) controls: PathBuf,
    pub(super) truekeys: PathBuf,
}

/// One value the page changed.
#[derive(Debug, PartialEq)]
pub(super) struct Change<'a> {
    file: char,
    key: &'a str,
    value: &'a str,
}

/// `s:upscaler=fsr`. `None`: nothing a page of ours says.
pub(super) fn change(line: &str) -> Option<Change<'_>> {
    let (file, rest) = line.split_once(':')?;
    let (key, value) = rest.split_once('=')?;
    let mut letters = file.chars();
    let (Some(file @ ('s' | 'u' | 'm' | 'c' | 'k' | 'p')), None) = (letters.next(), letters.next()) else { return None };
    let plain = (1..=64).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    // (The menu's file knows no comments, and a card is `#1` there.)
    let whole = value.len() <= 96 && value == value.trim() && !value.contains(|c: char| c.is_control() || c == ';' || (c == '#' && file != 'm'));
    // (Nothing, for a row of the menu's file or of ours: its default, which has no line there.)
    (plain && whole && (!value.is_empty() || matches!(file, 'm' | 'p'))).then_some(Change { file, key, value })
}

impl Change<'_> {
    /// A row of Rage Mode's.
    pub(super) fn is_rage(&self) -> bool {
        self.file == 'p' && self.key.starts_with("rage_")
    }
}

impl Files {
    fn of(&self, file: char) -> PathBuf {
        match file {
            'm' => self.data.join("menu_style.ini"),
            'c' => self.controls.clone(),
            'k' => self.truekeys.clone(),
            'p' => self.data.join(OWN),
            _ => self.data.join("settings.ini"),
        }
    }

    /// Everything the files have, by the page's names.
    pub(super) fn all(&self) -> Vec<(String, String)> {
        let mut all = Vec::new();
        for file in ['s', 'm', 'c', 'k', 'p'] {
            let Ok(text) = read(&self.of(file)) else { continue };
            for (key, value) in text.lines().filter_map(|line| entry(line, file != 'm')).filter(|(_, value)| !value.is_empty()) {
                let name = format!("{file}:{}", key.to_ascii_lowercase());
                all.retain(|(old, _)| *old != name);
                all.push((name, value.to_owned()));
            }
        }
        all
    }

    /// Writes the changes, each file once. An error names the file; those before it are written.
    pub(super) fn set(&self, changes: &[Change]) -> Result<(), String> {
        for group in ["su", "m", "c", "k", "p"] {
            let its: Vec<&Change> = changes.iter().filter(|c| group.contains(c.file)).collect();
            let Some(first) = its.first() else { continue };
            let path = self.of(first.file);
            let why = |e: io::Error| format!("{}: {e}", path.file_name().unwrap_or_default().to_string_lossy());
            let mut text = match read(&path) {
                Ok(text) => text,
                // (TrueKeys makes its own, with all its keys.)
                Err(e) if e.kind() == io::ErrorKind::NotFound && first.file != 'k' => String::new(),
                Err(e) => return Err(why(e)),
            };
            for change in its {
                if change.value.is_empty() {
                    text = without(&text, change.key);
                    continue;
                }
                let section = match change.file {
                    's' => Some(PICTURE),
                    'u' => Some(UNTESTED),
                    'k' => Some(MOUSE),
                    _ => None,
                };
                text = with(&text, change.key, change.value, section, change.file != 'm');
            }
            write(&path, &text).map_err(why)?;
        }
        Ok(())
    }
}

/// What our own file (`mars.ini` in `data`) has for a key.
pub(super) fn own(data: &Path, key: &str) -> Option<String> {
    let text = read(&data.join(OWN)).ok()?;
    text.lines().filter_map(|line| entry(line, true)).filter(|(name, value)| name.eq_ignore_ascii_case(key) && !value.is_empty()).map(|(_, value)| value.to_owned()).next_back()
}

/// A file's text. One that is not UTF-8 is not ours to write again.
fn read(path: &Path) -> io::Result<String> {
    String::from_utf8(std::fs::read(path)?).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "it is not saved as UTF-8 text"))
}

/// Through a new file put in its place, so that nobody sees half of one.
fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("ini.mars");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, path).inspect_err(|_| drop(std::fs::remove_file(&new)))
}

/// A line's key and value.
fn entry(line: &str, comments: bool) -> Option<(&str, &str)> {
    let line = line.trim_start_matches('\u{feff}').trim();
    if line.starts_with([';', '#', '[']) {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let value = if comments { value.split([';', '#']).next().unwrap_or("") } else { value };
    Some((key.trim(), value.trim())).filter(|(key, _)| !key.is_empty())
}

/// `text` with `key = value`: in place of the key's last line, else at the end of its section, else at the end of the text.
fn with(text: &str, key: &str, value: &str, section: Option<&str>, comments: bool) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let line = format!("{key} = {value}");
    if let Some(at) = lines.iter().rposition(|l| entry(l, comments).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key))) {
        let mark = if lines[at].starts_with('\u{feff}') { "\u{feff}" } else { "" };
        lines[at] = format!("{mark}{line}");
    } else if let Some(section) = section {
        let header = format!("[{section}]");
        let start = lines.iter().position(|l| l.trim_start_matches('\u{feff}').trim() == header).unwrap_or_else(|| {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(header);
            lines.len() - 1
        });
        let end = lines[start + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |n| start + 1 + n);
        let after = (start + 1..end).rev().find(|&at| entry(&lines[at], comments).is_some()).unwrap_or(start);
        lines.insert(after + 1, line);
    } else {
        lines.push(line);
    }
    lines.join(newline) + newline
}

/// `text` without the lines of `key`: how the game's menu keeps a default.
fn without(text: &str, key: &str) -> String {
    text.split_inclusive('\n').filter(|line| entry(line, false).is_none_or(|(k, _)| !k.eq_ignore_ascii_case(key))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_key_and_a_value_of_ours_are_a_change() {
        assert_eq!(change("s:upscaler=fsr"), Some(Change { file: 's', key: "upscaler", value: "fsr" }));
        assert_eq!(change("m:card_budget="), Some(Change { file: 'm', key: "card_budget", value: "" }));
        assert!(change("m:adapter=#1").is_some() && change("p:card=AMD/RDNA 2/16").is_some());
        for bad in ["upscaler=fsr", "x:a=b", "su:a=b", "s:a", "s:=b", "s:a=", "s:../a=b", "s:A=b", "s:a=b;c", "s:a=#1", "s:a=b\u{1}", "s:a= b"] {
            assert_eq!(change(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_changed_line_leaves_the_others_as_they_are() {
        let text = "; mine\r\n[picture]\r\nupscaler = dlss ; why\r\nhdr = on\r\n\r\n[untested]\r\ntaa = off\r\n";
        let new = with(text, "upscaler", "fsr", Some(PICTURE), true);
        assert_eq!(new, "; mine\r\n[picture]\r\nupscaler = fsr\r\nhdr = on\r\n\r\n[untested]\r\ntaa = off\r\n");
        let new = with(&new, "frame_rate", "120", Some(PICTURE), true);
        assert!(new.contains("hdr = on\r\nframe_rate = 120\r\n\r\n[untested]"), "{new}");
        assert_eq!(with("", "hdr", "on", Some(PICTURE), true), "[picture]\nhdr = on\n");
        assert_eq!(with("a = 1\n", "adapter", "#1", None, false), "a = 1\nadapter = #1\n");
        assert_eq!(without("a = 1\r\ncard_budget = 8192\r\nb = 2\r\n", "card_budget"), "a = 1\r\nb = 2\r\n");
        assert_eq!(without("a = 1\n", "card_budget"), "a = 1\n");
    }

    #[test]
    fn the_files_give_back_what_was_set() {
        let root = std::env::temp_dir().join(format!("mars-files-{}", std::process::id()));
        let files = Files { data: root.join("data"), controls: root.join("data/controls.ini"), truekeys: root.join("truekeys.ini") };
        let lines = ["s:upscaler=fsr", "u:taa=off", "m:adapter=#1", "c:lt_strength=80", "p:planet=still"];
        files.set(&lines.map(|l| change(l).unwrap())).unwrap();
        let all = files.all();
        for (name, value) in [("s:upscaler", "fsr"), ("s:taa", "off"), ("m:adapter", "#1"), ("c:lt_strength", "80"), ("p:planet", "still")] {
            assert!(all.contains(&(name.into(), value.into())), "{name}: {all:?}");
        }
        // (Not made without TrueKeys, and nothing that cannot be read is written over.)
        assert!(files.set(&[change("k:sensitivity=2.00").unwrap()]).is_err() && !files.truekeys.exists());
        std::fs::write(files.data.join("settings.ini"), b"\xff\xfeh\0d\0r\0").unwrap();
        assert!(files.set(&[change("s:hdr=on").unwrap()]).unwrap_err().starts_with("settings.ini"));
        assert_eq!(std::fs::read(files.data.join("settings.ini")).unwrap(), b"\xff\xfeh\0d\0r\0");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
