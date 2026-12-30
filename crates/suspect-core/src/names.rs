//! Mars' own names for its variables: `MARS_X` says what `SUSPECT_NATIVE_X` says, which is the name that the program this is made from gave it. The code
//! asks for the older ones, and scripts that set those go on working; so at the start each of ours is written under the older name, too.
//!
//! An older name that is set stays as it is: a start that Mars makes itself says there what it wants, with the player's own still beside it.

use std::ffi::{OsStr, OsString};

const OURS: &str = "MARS_";
const OLDER: &str = "SUSPECT_NATIVE_";

/// What is to be set, of the variables there are.
fn missing(all: &[(OsString, OsString)]) -> Vec<(String, OsString)> {
    // (Windows does not mind how they are written, and gives them back as whoever set them wrote them.)
    let written = |name: &OsStr| name.to_string_lossy().to_ascii_uppercase();
    let there: Vec<String> = all.iter().map(|(name, _)| written(name)).collect();
    let older = there.iter().map(|name| name.strip_prefix(OURS).filter(|rest| !rest.is_empty()).map(|rest| format!("{OLDER}{rest}")));
    older.zip(all).filter_map(|(older, (_, value))| Some((older.filter(|name| !there.contains(name))?, value.clone()))).collect()
}

/// Has every variable with a name of ours under its older name, too.
///
/// # Safety
/// No other thread runs yet: they might read a variable at the same moment.
pub unsafe fn apply() {
    let all: Vec<_> = std::env::vars_os().collect();
    for (name, value) in missing(&all) {
        // SAFETY: as the caller says.
        unsafe { std::env::set_var(name, value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_ours_says_the_same_as_the_older_one() {
        let all = |vars: &[(&str, &str)]| -> Vec<(String, String)> {
            let vars: Vec<_> = vars.iter().map(|&(name, value)| (name.into(), value.into())).collect();
            missing(&vars).into_iter().map(|(name, value)| (name, value.into_string().unwrap())).collect()
        };
        let of = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        assert_eq!(all(&[("PATH", "C:"), ("MARS_FPS", "60"), ("MARS_HOME", "D:/m")]), [of("SUSPECT_NATIVE_FPS", "60"), of("SUSPECT_NATIVE_HOME", "D:/m")]);
        // (Windows does not mind how they are written.)
        assert_eq!(all(&[("Mars_Fps", "60")]), [of("SUSPECT_NATIVE_FPS", "60")]);
        // The older one is there already.
        assert_eq!(all(&[("MARS_FPS", "60"), ("Suspect_Native_FPS", "30")]), []);
        assert_eq!(all(&[("MARS_", "1"), ("MARSHAL", "1"), ("MY_MARS_FPS", "1")]), []);
    }
}
