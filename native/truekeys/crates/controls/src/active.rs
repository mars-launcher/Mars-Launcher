//! Which keys do what with a `truekeys.ini`, for the menu of the program this is linked into: the actions a player knows, by where they count, with the
//! keys the file really gives them, and those that got in each other's way by a change of the player's.

use alloc::string::String;
use alloc::vec::Vec;

use crate::config::{key_code, key_name, Config, Target, What, WeaponOp};

/// What a row stands for.
#[derive(Clone, Copy, Debug)]
pub enum Does {
    /// An action of the game's (no `INPUT_`) and the way it is pushed.
    Act(&'static str, f32),
    /// A spare key the file uses as a go-between.
    Press(&'static str),
    Weapon(WeaponOp),
}

/// A row: `name` is what the menu's texts know it by.
#[derive(Debug)]
pub struct Row {
    pub name: &'static str,
    /// The player's state, and whether they aim.
    state: &'static str,
    aim: bool,
    does: Does,
}

const fn row(state: &'static str, name: &'static str, does: Does) -> Row {
    Row { name, state, aim: false, does }
}

const fn act(state: &'static str, name: &'static str, action: &'static str) -> Row {
    row(state, name, Does::Act(action, 1.0))
}

const fn back(state: &'static str, name: &'static str, action: &'static str) -> Row {
    row(state, name, Does::Act(action, -1.0))
}

const fn aim(name: &'static str, action: &'static str) -> Row {
    Row { name, state: "foot", aim: true, does: Does::Act(action, 1.0) }
}

/// The places, in the menu's order; the rows of one stand together.
pub const ROWS: &[Row] = &[
    back("foot", "forward", "MOVE_UD"),
    act("foot", "backward", "MOVE_UD"),
    back("foot", "left", "MOVE_LR"),
    act("foot", "right", "MOVE_LR"),
    act("foot", "jump", "JUMP"),
    act("foot", "sprint", "SPRINT"),
    act("foot", "crouch", "DUCK"),
    act("foot", "cover", "COVER"),
    act("foot", "enter", "ENTER"),
    act("foot", "pick_up", "PICKUP"),
    act("foot", "interact", "CONTEXT"),
    act("foot", "shoot", "ATTACK"),
    act("foot", "melee", "MELEE_ATTACK"),
    act("foot", "reload", "RELOAD"),
    act("foot", "weapon_wheel", "OPEN_WHEEL_MENU"),
    row("foot", "weapon_previous", Does::Weapon(WeaponOp::Prev)),
    row("foot", "weapon_next", Does::Weapon(WeaponOp::Next)),
    act("foot", "throw", "QUICK_THROW"),
    act("foot", "detonate", "DETONATE"),
    act("foot", "special", "SPECIAL_ABILITY"),
    act("foot", "ping", "PING"),
    act("foot", "phone", "PHONE"),
    act("foot", "map", "MAP"),
    act("foot", "radar", "SELECT_RADAR_MODE"),
    act("foot", "look_behind", "LOOK_BEHIND"),
    act("foot", "camera", "NEXT_CAMERA"),
    aim("aim", "AIM"),
    aim("precise_aim", "ACCURATE_AIM"),
    aim("shoulder", "SWITCH_SHOULDER"),
    aim("zoom_in", "SNIPER_ZOOM_IN_SECONDARY"),
    aim("zoom_out", "SNIPER_ZOOM_OUT_SECONDARY"),
    act("car", "accelerate", "VEH_ACCELERATE"),
    act("car", "brake", "VEH_BRAKE"),
    back("car", "steer_left", "VEH_CAR_TURN_LR"),
    act("car", "steer_right", "VEH_CAR_TURN_LR"),
    act("car", "handbrake", "VEH_HANDBRAKE"),
    act("car", "boost", "VEH_CAR_BOOST"),
    act("car", "horn", "VEH_HORN"),
    act("car", "headlights", "VEH_HEADLIGHT_NEXT"),
    act("car", "duck", "VEH_DUCK"),
    act("car", "shoot", "VEH_ATTACK"),
    act("car", "aim", "VEH_AIM"),
    act("car", "weapon_previous", "VEH_SELECT_PREV_WEAPON"),
    act("car", "weapon_next", "VEH_SELECT_NEXT_WEAPON"),
    row("car", "radio", Does::Press("F15")),
    act("car", "leave", "VEH_EXIT"),
    act("car", "look_behind", "LOOK_BEHIND"),
    act("car", "camera", "NEXT_CAMERA"),
    act("boat", "accelerate", "VEH_BOAT_ACCELERATE"),
    act("boat", "brake", "VEH_BOAT_BRAKE"),
    back("boat", "steer_left", "VEH_BOAT_TURN_LR"),
    act("boat", "steer_right", "VEH_BOAT_TURN_LR"),
    act("boat", "leave", "VEH_EXIT"),
    act("heli", "climb", "VEH_FLY_THROTTLE_UP"),
    act("heli", "descend", "VEH_FLY_THROTTLE_DOWN"),
    act("heli", "turn_left", "VEH_FLY_YAW_LEFT"),
    act("heli", "turn_right", "VEH_FLY_YAW_RIGHT"),
    back("heli", "nose_down", "VEH_FLY_PITCH_UD"),
    act("heli", "nose_up", "VEH_FLY_PITCH_UD"),
    back("heli", "roll_left", "VEH_FLY_ROLL_LR"),
    act("heli", "roll_right", "VEH_FLY_ROLL_LR"),
    act("heli", "shoot", "VEH_FLY_ATTACK"),
    act("heli", "leave", "VEH_EXIT"),
    act("plane", "faster", "VEH_PLANE_THROTTLE_UP"),
    act("plane", "slower", "VEH_PLANE_THROTTLE_DOWN"),
    act("plane", "turn_left", "VEH_PLANE_YAW_LEFT"),
    act("plane", "turn_right", "VEH_PLANE_YAW_RIGHT"),
    back("plane", "nose_down", "VEH_PLANE_PITCH_UD"),
    act("plane", "nose_up", "VEH_PLANE_PITCH_UD"),
    back("plane", "roll_left", "VEH_PLANE_ROLL_LR"),
    act("plane", "roll_right", "VEH_PLANE_ROLL_LR"),
    act("plane", "shoot", "VEH_PLANE_ATTACK"),
    act("plane", "leave", "VEH_EXIT"),
    act("menu", "accept", "FRONTEND_ACCEPT"),
    act("menu", "back", "FRONTEND_CANCEL"),
    act("menu", "up", "FRONTEND_UP"),
    act("menu", "down", "FRONTEND_DOWN"),
    act("menu", "previous_page", "FRONTEND_LB"),
    act("menu", "next_page", "FRONTEND_RB"),
    act("menu", "pause", "FRONTEND_PAUSE"),
];

impl Row {
    /// Where it counts: `foot`, `aim`, `car`, `boat`, `heli`, `plane` or `menu`.
    pub fn place(&self) -> &'static str {
        if self.aim { "aim" } else { self.state }
    }

    fn keys(&self, cfg: &Config) -> Vec<u16> {
        let chain = cfg.chain(self.state, self.aim);
        // The game's own table has one key for an action: the first that is named. (`X-` is half of an axis there.)
        let native = match self.does {
            Does::Act(action, way) => {
                let is = |name: &str| if way < 0.0 { name.strip_suffix('-') == Some(action) } else { name == action || name.strip_suffix('+') == Some(action) };
                cfg.keybind.iter().find(|(name, _)| is(name)).map(|&(_, key)| key)
            }
            Does::Press(key) => key_code(key),
            Does::Weapon(_) => None,
        };
        let hits = |t: &Target| match (&t.what, self.does) {
            (What::Key(key), _) => native == Some(*key),
            (What::Action(name, _, value), Does::Act(action, way)) => name == action && *value * way > 0.0,
            (What::Weapon(op), Does::Weapon(wanted)) => *op == wanted,
            _ => false,
        };
        // (The first section that names a key decides. A tap of what another key holds is a trick of the file's, not the action's key.)
        let (mut held, mut tapped) = (Vec::new(), Vec::new());
        for key in cfg.keys() {
            let targets = cfg.lookup(&chain, key).unwrap_or_default();
            if targets.iter().any(|t| hits(t) && !t.tap) {
                held.push(key);
            } else if targets.iter().any(hits) {
                tapped.push(key);
            }
        }
        held.extend(native.filter(|key| !spare(*key)));
        let mut keys = if held.is_empty() { tapped } else { held };
        keys.sort_unstable();
        keys.dedup();
        keys
    }
}

/// F13 to F24: no keyboard has them.
fn spare(key: u16) -> bool {
    (0x7C..=0x87).contains(&key)
}

/// What the rows have with a file.
#[derive(Debug, Default)]
pub struct Active {
    /// The keys of each of [`ROWS`], by name; none: nothing does it.
    pub keys: Vec<Vec<String>>,
    /// The first other row in the same place that has one of its keys, if the usual file does not have the two on one key as well.
    pub clash: Vec<Option<usize>>,
    /// The lines of the file nobody understood, and why.
    pub notes: Vec<String>,
}

/// `text`: the file, `usual`: the one it comes from.
pub fn of(text: &str, usual: &str) -> Active {
    let (cfg, notes) = Config::parse(text);
    let read = |cfg: &Config| -> Vec<Vec<u16>> { ROWS.iter().map(|row| row.keys(cfg)).collect() };
    let (now, before) = (read(&cfg), read(&Config::parse(usual).0));
    let clash = clashes(&now, &before, |a, b| ROWS[a].place() == ROWS[b].place());
    Active { keys: now.iter().map(|keys| keys.iter().map(|&key| key_name(key)).collect()).collect(), clash, notes }
}

/// For each row the first other one that shares a key with it, `now` but not in the `usual` ones. `together`: whether the two can count at one time.
pub fn clashes<K: PartialEq>(now: &[Vec<K>], usual: &[Vec<K>], together: impl Fn(usize, usize) -> bool) -> Vec<Option<usize>> {
    let share = |of: &[Vec<K>], a: usize, b: usize| of[a].iter().any(|key| of[b].contains(key));
    (0..now.len()).map(|a| (0..now.len()).find(|&b| a != b && together(a, b) && share(now, a, b) && !share(usual, a, b))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    const USUAL: &str = include_str!("../../../config/truekeys.ini");

    fn at(place: &str, name: &str) -> usize {
        ROWS.iter().position(|row| row.place() == place && row.name == name).unwrap()
    }

    fn keys(active: &Active, place: &str, name: &str) -> String {
        active.keys[at(place, name)].join(" ")
    }

    #[test]
    fn the_usual_file_has_a_key_for_every_row_and_no_clash() {
        let usual = of(USUAL, USUAL);
        for (i, row) in ROWS.iter().enumerate() {
            assert!(!usual.keys[i].is_empty(), "{row:?}");
            assert_eq!(usual.clash[i], None, "{row:?}");
        }
        let is = |place, name| keys(&usual, place, name);
        assert_eq!([is("foot", "forward"), is("foot", "jump"), is("foot", "weapon_wheel"), is("foot", "camera")], ["W", "Space", "Tab", "V"]);
        assert_eq!([is("aim", "shoulder"), is("car", "radio"), is("heli", "nose_down")], ["X", "Q", "Num8"]);
        assert_eq!(is("menu", "accept"), "Mouse1 Enter Space");
    }

    #[test]
    fn what_the_player_changed_is_shown_and_a_shared_key_is_marked_where_both_count() {
        let changed = USUAL.replacen("\nSpace = JUMP", "\nF = JUMP", 1);
        assert_ne!(changed, USUAL);
        let now = of(&changed, USUAL);
        let (jump, enter) = (at("foot", "jump"), at("foot", "enter"));
        assert_eq!(keys(&now, "foot", "jump"), "F");
        assert_eq!((now.clash[jump], now.clash[enter]), (Some(enter), Some(jump)));
        // (Getting out of a car is on that key too, but nobody jumps there.)
        assert_eq!(now.clash[at("car", "leave")], None);
    }

    #[test]
    fn a_section_of_the_state_comes_first_and_an_empty_line_takes_the_key_away() {
        let now = of("[common]\nV = NEXT_CAMERA\nB = NEXT_CAMERA\n[foot]\nV =\nnonsense\n[car]\nV = VEH_HORN\n", "");
        assert_eq!([keys(&now, "foot", "camera"), keys(&now, "car", "horn"), keys(&now, "foot", "jump")], ["B", "V", ""]);
        assert_eq!(now.notes.len(), 1);
    }

    #[test]
    fn rows_that_share_a_key_as_delivered_do_not_clash() {
        let rows = |keys: [&str; 3]| keys.map(|k| vec![k.to_string()]).to_vec();
        assert_eq!(clashes(&rows(["R", "R", "T"]), &rows(["F", "F", "T"]), |_, _| true), vec![None; 3]);
        assert_eq!(clashes(&rows(["T", "F", "T"]), &rows(["F", "F", "T"]), |_, _| true), vec![Some(2), None, Some(0)]);
        assert_eq!(clashes(&rows(["T", "F", "T"]), &rows(["F", "F", "T"]), |_, _| false), vec![None; 3]);
    }
}
