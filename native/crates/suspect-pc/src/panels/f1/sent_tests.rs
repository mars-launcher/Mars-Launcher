//! The files players send each other, settings and keys: they have Mars' name, and those with the name from before are read as well.
use super::{keybinds, share};

#[test]
fn a_settings_file_has_our_name_and_one_with_the_older_is_read() {
    let ours = share::render(&[]);
    assert!(ours.contains("\n[mars-settings]\nformat = mars-settings\nversion = 1\n") && !ours.to_lowercase().contains("suspect"), "{ours}");
    let body = "version = 1\n[menu]\nsee = 30\n";
    for name in ["mars-settings", "suspect-settings"] {
        for text in [format!("[{name}]\nformat = {name}\n{body}"), format!("[{name}]\n{body}")] {
            let plan = share::plan(&share::parse(&text).unwrap_or_else(|why| panic!("{why}: {text}")));
            assert_eq!((plan.menu.as_slice(), plan.ignored.len(), plan.skipped.len()), (&[share::MenuSet::See(30)][..], 0, 0), "{text}");
        }
    }
    assert!(share::parse(&format!("[other-settings]\n{body}")).is_err());
    assert!(share::parse(&format!("[mars-settings]\nformat = something-else\n{body}")).is_err());
}

#[test]
fn a_keybind_preset_has_our_name_and_one_with_the_older_is_read() {
    let older = "[preset]\nformat = suspect-keybinds\nversion = 1\nname = Shared\nauthor = me\nsuspect = v3.0.1\n\n[bindings]\nprofile = suspect\n";
    let read = keybinds::parse(older, "file").unwrap();
    assert_eq!((read.name.as_str(), read.build.as_str()), ("Shared", "v3.0.1"));
    let ours = keybinds::render(&read);
    assert!(ours.contains("format = mars-keybinds\n") && ours.contains("\nbuild = v3.0.1\n") && !ours.contains("suspect ="), "{ours}");
    let again = keybinds::parse(&ours, "file").unwrap();
    assert_eq!((again.name.as_str(), again.build.as_str()), ("Shared", "v3.0.1"));
    assert!(keybinds::parse(&older.replace("suspect-keybinds", "something-else"), "file").is_err());
}
