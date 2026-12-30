//! The key rows of the menu, pressed as a player presses them (`docs/superpowers/reports/2026-12-29-audit-and-baseline.md`, "Key bindings").
//!
//! A program reads the files of the keys once. So each part here is played in a program of its own, with files of its own, and what it left is read by
//! another one: that is a new start of the game.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::base::mouse::{self, CONTROLS};
use super::look::{self, Item};
use super::menu::{CONFIRM, DOWN, RESET, RIGHT, TOGGLE, input_with_state};
use super::state;

const PART: &str = "SUSPECT_NATIVE_TEST_PART";

/// The files of one player.
struct Player(PathBuf);

impl Player {
    fn new(name: &str) -> Player {
        let folder = std::env::temp_dir().join(format!("mars-keys-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("menu_style.ini"), "language = en\n").unwrap();
        std::fs::write(folder.join("controls.ini"), "; mine\nprofile = suspect\nvibration_strength = 40\n").unwrap();
        Player(folder)
    }

    fn starts(&self, part: &str) {
        self.starts_with(part, "suspect");
    }

    /// `whose`: whose controls the keyboard has.
    fn starts_with(&self, part: &str, whose: &str) {
        self.starts_as(part, whose, "");
    }

    /// `console`: what the start says of it.
    fn starts_as(&self, part: &str, whose: &str, console: &str) {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["panels::f1::keys_tests::a_part_in_a_program_of_its_own", "--exact", "--ignored", "--nocapture"])
            .env(PART, part)
            .env("SUSPECT_NATIVE_PC_CONTROLS", whose)
            .env("SUSPECT_NATIVE_MNK_BINDINGS", self.0.join("bindings.ini"))
            .env("SUSPECT_NATIVE_CONTROLS_INI", self.0.join("controls.ini"))
            .env("SUSPECT_NATIVE_DATA_DIR", &self.0)
            .env("SUSPECT_NATIVE_HOME", &self.0)
            .env("SUSPECT_NATIVE_CONSOLE", console)
            .env_remove("SUSPECT_NATIVE_MNK")
            .env_remove("SUSPECT_NATIVE_CONTROLS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{part}: {said}\n{}", String::from_utf8_lossy(&out.stderr));
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_new_key_takes_the_place_of_all_the_old_ones() {
    let player = Player::new("replace");
    player.starts("replace");
    player.starts("replaced");
}

#[test]
fn a_key_that_is_listened_for_does_nothing_else_and_esc_leaves_all_as_it_was() {
    Player::new("listen").starts("listen");
}

#[test]
fn a_row_goes_back_to_what_was_delivered() {
    let player = Player::new("row");
    player.starts("reset a row");
    player.starts("as delivered");
}

#[test]
fn all_rows_go_back_to_what_was_delivered() {
    let player = Player::new("all");
    player.starts("reset all");
    player.starts("as delivered");
}

#[test]
fn a_key_stays_with_its_row_after_a_new_start() {
    let player = Player::new("shared");
    player.starts("share");
    player.starts("shared");
}

#[test]
fn with_truekeys_the_key_bindings_say_whose_keys_count() {
    Player::new("truekeys").starts_with("truekeys", "truekeys");
}

#[test]
fn the_console_is_auto_until_one_is_chosen_and_x_makes_it_auto_again() {
    Player::new("console").starts("console");
}

#[test]
fn a_console_the_start_asks_for_stays_and_auto_goes_by_the_card() {
    let player = Player::new("console-said");
    player.starts_as("console said", "suspect", "default");
    player.starts_as("console said", "suspect", "series-s");
}

// ---- What is played -------------------------------------------------------------------------------------------------------------------------------

/// Every row and its keys.
fn rows() -> BTreeMap<&'static str, String> {
    CONTROLS.iter().filter(|m| mouse::there_is(m.key)).map(|m| (m.key, mouse::binding_text(m.key).unwrap())).collect()
}

fn keys(row: &str) -> String {
    mouse::binding_text(row).unwrap()
}

fn press(what: u32) {
    input_with_state(what, 0, &[]);
    input_with_state(0, 0, &[]);
}

/// The cursor is on that row.
fn on(row: &str) {
    let at = CONTROLS.iter().position(|m| m.key == row).unwrap();
    assert!(look::go_to(state().as_mut().unwrap(), Item::Bind(at)), "{row} is in the menu");
}

/// These keys go down while the row listens, and up again.
fn give(vks: &[u8]) {
    assert!(suspect_input::mnk::capturing_rebind());
    input_with_state(0, 0, vks);
    input_with_state(0, 0, &[]);
    assert!(!suspect_input::mnk::capturing_rebind());
}

fn bind(row: &str, vks: &[u8]) {
    on(row);
    press(CONFIRM);
    give(vks);
}

fn line(folder: &Path, file: &str, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(folder.join(file)).unwrap();
    let mut lines = text.lines().filter_map(|line| line.split_once('=')).filter(|(of, _)| of.trim().eq_ignore_ascii_case(name));
    let first = lines.next().map(|(_, value)| value.trim().to_owned());
    assert!(lines.next().is_none(), "{name} is in {file} once");
    first
}

const ESC: u8 = 0x1b;
const TAB: u8 = 0x09;
const SHIFT: u8 = 0xa0;
const SPACE: u8 = 0x20;
const BACKSPACE: u8 = 0x08;
const F6: u8 = 0x75;
const F10: u8 = 0x79;
const F: u8 = b'F';
const K: u8 = b'K';
const P: u8 = b'P';

#[test]
#[ignore = "played by the tests here, with files of its own"]
fn a_part_in_a_program_of_its_own() {
    let Ok(part) = std::env::var(PART) else { return };
    let folder = PathBuf::from(std::env::var_os("SUSPECT_NATIVE_DATA_DIR").unwrap());
    let file = folder.join("settings.ini");
    crate::settings::load(file.clone());
    super::load(file);
    press(TOGGLE);
    assert!(super::menu_open());
    if part == "truekeys" {
        assert!(suspect_input::truekeys::on());
        let s = state();
        let shown = look::section(s.as_ref().unwrap(), "look.section.bindings");
        let whose = Item::Start(super::extra::start("pc_controls").unwrap());
        assert!(shown == [whose, Item::ResetControls], "{} rows", shown.len());
        // (Only there: a row that is twice on a page is two places for the cursor.)
        assert!(!look::section(s.as_ref().unwrap(), "look.section.input").contains(&whose));
        return;
    }
    assert!(!suspect_input::truekeys::on());
    if part.starts_with("console") {
        use crate::profile::{Choice, small_by_card};
        let by_card = if small_by_card(crate::render::card_memory_to_be()) { "series-s" } else { "series-x" };
        let running = || std::env::var("SUSPECT_NATIVE_CONSOLE").unwrap();
        let kept = || line(&folder, "menu_style.ini", "console");
        assert!(look::go_to(state().as_mut().unwrap(), Item::Console));
        if part == "console said" {
            // (The first start asks for `default`, the second for `series-s`.)
            assert!(super::menu::console_fixed() && [by_card, "series-s"].contains(&running().as_str()), "{}", running());
            press(CONFIRM);
            assert_eq!(kept(), None, "what the start said stays");
            return;
        }
        assert_eq!((running().as_str(), kept()), (by_card, None));
        for choice in [Some("series-x"), Some("series-s"), None, Some("series-x")] {
            press(RIGHT);
            assert_eq!(kept().as_deref(), choice);
            let small = choice.map_or(by_card == "series-s", |name| name == "series-s");
            assert_eq!(super::menu::series_s(state().as_ref().unwrap()), small);
        }
        // Enter opens the list of the three, and takes the one below.
        press(CONFIRM);
        assert_eq!(kept().as_deref(), Some("series-x"));
        press(DOWN);
        press(CONFIRM);
        assert_eq!(kept().as_deref(), Some("series-s"));
        press(RESET);
        assert_eq!((kept(), super::menu::console(state().as_ref().unwrap())), (None, Choice::Auto));
        assert_eq!(running(), by_card, "it counts from the next start on");
        return;
    }
    // (What the file of a new player gives every row.)
    let delivered = folder.join("delivered.txt");
    if !delivered.is_file() {
        std::fs::write(&delivered, format!("{:#?}", rows())).unwrap();
    }
    let delivered = std::fs::read_to_string(&delivered).unwrap();
    let in_bindings = |name: &str| line(&folder, "bindings.ini", name);
    let in_controls = |name: &str| line(&folder, "controls.ini", name);
    match part.as_str() {
        "replace" => {
            on("menu");
            press(RIGHT);
            give(&[P]);
            assert_eq!((keys("menu"), in_bindings("Menu")), ("Esc, P".into(), Some("Esc, P".into())), "Right adds one");
            bind("menu", &[F]);
            assert_eq!((keys("menu"), in_bindings("Menu")), ("F".into(), Some("F".into())), "never `F, P`");
            // The rows that are delivered with two keys.
            for (row, of) in [("jump", "X"), ("cover", "RB"), ("look_behind", "RS"), ("focus", "Focus")] {
                assert!(keys(row).contains(", "), "{row} has two");
                bind(row, &[K]);
                assert_eq!((keys(row), in_bindings(of)), ("K".into(), Some("K".into())), "{row}");
            }
            // One that the row has already: the others go all the same.
            on("jump");
            press(RIGHT);
            give(&[P]);
            assert_eq!(keys("jump"), "K, P");
            bind("jump", &[P]);
            assert_eq!(keys("jump"), "P");
            // One line of the file, two rows of the menu: the other row keeps its own.
            bind("sprint", &[F]);
            assert_eq!([keys("sprint"), keys("confirm")], ["F", "Enter"]);
            // ... but for a key that this row is given.
            bind("reload", &[BACKSPACE]);
            assert_eq!([keys("reload"), keys("cancel")], ["Backspace", "none"]);
        }
        "replaced" => {
            assert_eq!(["menu", "jump", "cover", "look_behind", "focus", "sprint", "confirm"].map(keys), ["F", "P", "K", "K", "K", "F", "Enter"]);
            assert_eq!([keys("reload"), keys("cancel")], ["Backspace", "none"]);
        }
        "listen" => {
            let files = || ["bindings.ini", "controls.ini"].map(|name| std::fs::read(folder.join(name)).unwrap());
            let page = || look::page_now(state().as_ref().unwrap());
            let (before, was) = (files(), rows());
            // Esc: nothing was changed, in no file either.
            bind("jump", &[ESC]);
            assert!(files() == before && rows() == was);
            // Where Esc is a key like another, F10 gives up.
            bind("menu", &[F10]);
            assert!(files() == before && rows() == was && super::menu_open());
            // What moves, chooses, closes or resets in the menu is only a key now.
            on("view");
            let at = page();
            for (vks, name) in [(&[TAB][..], "Tab"), (&[SHIFT, TAB], "Tab"), (&[F6], "F6"), (&[SPACE], "Space"), (&[SHIFT], "Shift")] {
                bind("view", vks);
                assert_eq!(keys("view"), name);
                assert!(super::menu_open() && page() == at);
            }
            bind("menu", &[ESC]);
            assert!(keys("menu") == "Esc" && super::menu_open());
        }
        "reset a row" => {
            let was = rows();
            // Again and again: also when it has its delivered keys already.
            for _ in 0..2 {
                bind("jump", &[F]);
                assert_eq!(keys("jump"), "F");
                for _ in 0..2 {
                    on("jump");
                    press(RESET);
                    assert_eq!(keys("jump"), "Space, X");
                }
            }
            // One that Darner's file has: its line is gone again.
            bind("nitrous", &[K]);
            assert_eq!(in_controls("nitrous").as_deref(), Some("K"));
            on("nitrous");
            press(RESET);
            assert_eq!((keys("nitrous"), in_controls("nitrous")), ("none".into(), None));
            // Every row there is.
            for row in was.keys() {
                mouse::rebind_control(row, K).unwrap();
                on(row);
                press(RESET);
                assert_eq!(keys(row), was[row], "{row}");
            }
            assert_eq!(rows(), was);
            assert_eq!(in_controls("vibration_strength").as_deref(), Some("40"), "what is not a key stays");
        }
        "reset all" => {
            for row in rows().keys() {
                mouse::rebind_control(row, K).unwrap();
            }
            mouse::set_sensitivity(3.0).unwrap();
            mouse::set_wheel_invert(true).unwrap();
            assert!(look::go_to(state().as_mut().unwrap(), Item::ResetControls));
            press(CONFIRM);
            assert_eq!(keys("jump"), "K", "it asks first");
            press(CONFIRM);
            assert!(!mouse::wheel_invert() && (mouse::look_sensitivity() - 1.0).abs() < 1e-4);
            assert_eq!(in_controls("vibration_strength").as_deref(), Some("40"), "what is not a key stays");
            assert_eq!(format!("{:#?}", rows()), delivered);
        }
        "as delivered" => {
            assert_eq!(format!("{:#?}", rows()), delivered);
            assert!(!mouse::wheel_invert() && (mouse::look_sensitivity() - 1.0).abs() < 1e-4);
        }
        "share" => {
            bind("confirm", &[P]);
            bind("interact", &[K]);
            assert_eq!(["sprint", "confirm", "dpad_right", "interact"].map(keys), ["Shift", "P", "Right", "K"]);
        }
        "shared" => {
            assert_eq!(["sprint", "confirm", "dpad_right", "interact"].map(keys), ["Shift", "P", "Right", "K"]);
        }
        _ => panic!("no part {part}"),
    }
}
